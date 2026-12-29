//! Сколько запросов каждого вида принимает сервер. До входа считается адрес, после входа
//! человек: общий адрес офиса или оператора никому не мешает.

use crate::{
    rate_limit::{Quota, RateLimiter, network_of},
    state::GatewayState,
};
use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, request::Parts},
};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto};
use std::{
    convert::Infallible,
    net::{IpAddr, SocketAddr},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

const fn quota(burst: u32, per_minute: u32) -> Quota {
    Quota { burst, per_minute }
}

/// Проверка имени при регистрации и завершение начатого входа.
const PUBLIC: Quota = quota(120, 120);
const LOG_AUDIT: Quota = quota(300, 300);
/// Чтение: список чатов, история, ключи.
const READ: Quota = quota(600, 1_200);
/// Отправка, правка, удаление, отметки прочтения.
const WRITE: Quota = quota(600, 600);
/// Поиск людей: быстрее нельзя, чтобы не выгрузили список всех пользователей.
const SEARCH: Quota = quota(60, 60);
/// Фрагменты файлов: до 128 КБ каждый, запаса хватает на два файла по 50 МБ сразу.
const UPLOAD: Quota = quota(800, 2_400);
/// Доказательства журнала ключей, их расчет дороже чтения.
const PROOF: Quota = quota(600, 300);

/// Имя, пароль и завершение устройств: руками чаще не нажать, а об имени узнают все собеседники.
const ACCOUNT: Quota = quota(30, 30);

/// «Печатает» и «записывает голосовое» со всех соединений человека вместе.
const SIGNAL: Quota = quota(40, 300);

/// Сообщения человеку, который еще ни разу не ответил. Считаются отдельно для каждой пары.
const UNANSWERED: Quota = quota(100, 60);

/// Скольким новым людям можно написать за час: рассылка незнакомцам упрется в этот предел.
const NEW_CHATS_PER_HOUR: u32 = 60;

type ByUser = RateLimiter<String>;

pub struct Limits {
    sign_in: RateLimiter<IpAddr>,
    public: RateLimiter<IpAddr>,
    /// Новые аккаунты: каждый получает место на диске.
    register: RateLimiter<IpAddr>,
    log_audit: RateLimiter<IpAddr>,
    read: ByUser,
    write: ByUser,
    search: ByUser,
    upload: ByUser,
    proof: ByUser,
    account: ByUser,
    signal: ByUser,
    unanswered: ByUser,
    new_chats: ByUser,
    rejected: AtomicU64,
}

impl Limits {
    #[must_use]
    pub fn new(auth_attempts_per_minute: u32, registrations_per_hour: u32) -> Self {
        let sign_in = quota(auth_attempts_per_minute, auth_attempts_per_minute);
        Self {
            sign_in: RateLimiter::new(sign_in),
            public: RateLimiter::new(PUBLIC),
            register: RateLimiter::hourly(registrations_per_hour),
            log_audit: RateLimiter::new(LOG_AUDIT),
            read: RateLimiter::new(READ),
            write: RateLimiter::new(WRITE),
            search: RateLimiter::new(SEARCH),
            upload: RateLimiter::new(UPLOAD),
            proof: RateLimiter::new(PROOF),
            account: RateLimiter::new(ACCOUNT),
            signal: RateLimiter::new(SIGNAL),
            unanswered: RateLimiter::new(UNANSWERED),
            new_chats: RateLimiter::hourly(NEW_CHATS_PER_HOUR),
            rejected: AtomicU64::new(0),
        }
    }

    fn count(&self, is_allowed: bool) -> bool {
        if !is_allowed {
            self.rejected.fetch_add(1, Ordering::Relaxed);
        }
        is_allowed
    }

    /// Запрос вошедшего человека.
    pub fn allow_user(&self, username: &str, req: &ClientWireRequestProto, now_ms: u64) -> bool {
        use ClientWireOp as Op;
        let limiter = match Op::try_from_proto(req.op) {
            Some(Op::SearchDirectory) if !req.search_query.trim().is_empty() => &self.search,
            Some(Op::UploadMediaChunk) => &self.upload,
            Some(Op::FetchKeyLog | Op::AuditKeyLog) => &self.proof,
            Some(
                Op::EndDevice
                | Op::EndOtherDevices
                | Op::ChangeDisplayName
                | Op::StartPasswordChange
                | Op::FinishPasswordChange
                | Op::ConfirmLogin,
            ) => &self.account,
            Some(
                Op::SendChatMessage
                | Op::EditChatMessage
                | Op::DeleteChatMessage
                | Op::MarkChatRead
                | Op::PublishChatKey
                | Op::DiscardMediaUpload
                | Op::StorePrivateData,
            ) => &self.write,
            _ => &self.read,
        };
        self.count(limiter.allow(username.to_string(), now_ms))
    }

    pub fn allow_signal(&self, username: &str, now_ms: u64) -> bool {
        self.count(self.signal.allow(username.to_string(), now_ms))
    }

    /// Можно ли написать еще человеку, который ни разу не ответил.
    pub fn allow_unanswered(&self, sender: &str, recipient: &str, now_ms: u64) -> bool {
        // В именах нет пробелов, поэтому разные пары не смешаются
        let pair = format!("{sender} {recipient}");
        self.count(self.unanswered.allow(pair, now_ms))
    }

    /// Можно ли начать переписку еще с одним человеком.
    pub fn allow_new_chat(&self, sender: &str, now_ms: u64) -> bool {
        self.count(self.new_chats.allow(sender.to_string(), now_ms))
    }

    /// Сколько запросов отклонено с запуска.
    pub fn rejected(&self) -> u64 {
        self.rejected.load(Ordering::Relaxed)
    }

    pub fn forget_idle(&self, now_ms: u64) {
        for limiter in [&self.sign_in, &self.public, &self.register, &self.log_audit] {
            limiter.forget_idle(now_ms);
        }
        for limiter in [
            &self.read,
            &self.write,
            &self.search,
            &self.upload,
            &self.proof,
            &self.account,
            &self.signal,
            &self.unanswered,
            &self.new_chats,
        ] {
            limiter.forget_idle(now_ms);
        }
    }
}

/// Адрес, с которого пришел запрос.
#[derive(Clone, Copy, Debug)]
pub struct ClientAddr(Option<IpAddr>);

impl ClientAddr {
    fn check(self, state: &GatewayState, limiter: &RateLimiter<IpAddr>) -> bool {
        let is_allowed = self
            .0
            .is_none_or(|addr| limiter.allow(network_of(addr), GatewayState::now_ms()));
        state.limits.count(is_allowed)
    }

    /// Операция до входа. Начало входа и регистрации ограничено строже: на них строится перебор.
    pub fn may_call(self, state: &GatewayState, op: ClientWireOp) -> bool {
        let is_sign_in = matches!(
            op,
            ClientWireOp::StartLogin
                | ClientWireOp::StartRegister
                | ClientWireOp::FinishRegister
                | ClientWireOp::StartPasswordReset
                | ClientWireOp::SsoLogin
        );
        let limiter = if is_sign_in {
            &state.limits.sign_in
        } else {
            &state.limits.public
        };
        self.check(state, limiter)
            && (op != ClientWireOp::FinishRegister || self.check(state, &state.limits.register))
    }

    #[must_use]
    pub const fn ip(self) -> Option<IpAddr> {
        self.0
    }

    pub fn may_audit_log(self, state: &GatewayState) -> bool {
        self.check(state, &state.limits.log_audit)
    }
}

/// За доверенным прокси берется последний адрес `X-Forwarded-For`: его дописал сам прокси,
/// а предыдущие мог прислать клиент.
fn forwarded_addr(headers: &HeaderMap) -> Option<IpAddr> {
    headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()?
        .to_str()
        .ok()?
        .rsplit(',')
        .next()?
        .trim()
        .parse()
        .ok()
}

impl FromRequestParts<Arc<GatewayState>> for ClientAddr {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<GatewayState>,
    ) -> Result<Self, Self::Rejection> {
        let forwarded = state
            .trust_proxy
            .then(|| forwarded_addr(&parts.headers))
            .flatten();
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0.ip());
        Ok(Self(forwarded.or(peer)))
    }
}
