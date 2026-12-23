//! `key-log-auditor <адрес сервера> <файл> [--accept-generation N]`
//!
//! Код завершения: 0 все честно, 1 сервер недоступен или ошибка запуска, 2 нарушение.

use cryptox_proto::KeyLogAuditProto;
use key_log_auditor::{AuditError, follow};
use std::{path::PathBuf, process::ExitCode, time::Duration};

const USAGE: &str = "key-log-auditor <https://адрес-сервера> <файл> [--accept-generation N]";
const TIMEOUT: Duration = Duration::from_secs(30);
const TOO_MANY_REQUESTS: u16 = 429;
/// Сервер ограничивает число запросов в минуту.
const BUSY_PAUSE: Duration = Duration::from_secs(20);
const MAX_WAITS: u32 = 6;
const MAX_REPLY_BYTES: u64 = 64 * 1024 * 1024;

struct Args {
    server: String,
    state: PathBuf,
    accepted_generation: Option<u64>,
}

fn parse(args: &[String]) -> Option<Args> {
    let (server, state, rest) = match args {
        [server, state, rest @ ..] => (server, state, rest),
        _ => return None,
    };
    let accepted_generation = match rest {
        [] => None,
        [flag, number] if flag == "--accept-generation" => Some(number.parse().ok()?),
        _ => return None,
    };
    Some(Args {
        server: server.trim_end_matches('/').to_string(),
        state: PathBuf::from(state),
        accepted_generation,
    })
}

fn unavailable(e: ureq::Error) -> AuditError {
    AuditError::Unavailable(e.to_string())
}

fn fetch(agent: &ureq::Agent, server: &str, epoch: u64) -> Result<KeyLogAuditProto, AuditError> {
    let url = format!("{server}/key-log/audit/{epoch}");
    let mut reply = agent.get(&url).call();
    for _ in 0..MAX_WAITS {
        if !matches!(reply, Err(ureq::Error::StatusCode(TOO_MANY_REQUESTS))) {
            break;
        }
        std::thread::sleep(BUSY_PAUSE);
        reply = agent.get(&url).call();
    }
    let raw = reply
        .map_err(unavailable)?
        .body_mut()
        .with_config()
        .limit(MAX_REPLY_BYTES)
        .read_to_vec()
        .map_err(unavailable)?;
    KeyLogAuditProto::from_wire_bytes(&raw)
        .map_err(|_| cryptox_keylog::KeyLogError::Malformed.into())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(args) = parse(&args) else {
        eprintln!("{USAGE}");
        return ExitCode::from(1);
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    let result = follow(&args.state, args.accepted_generation, |epoch| {
        fetch(&agent, &args.server, epoch)
    });
    match result {
        Ok(size) => {
            println!("журнал честный, проверено записей: {size}");
            ExitCode::SUCCESS
        }
        Err(e @ (AuditError::Violation(_) | AuditError::NewGeneration { .. })) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}
