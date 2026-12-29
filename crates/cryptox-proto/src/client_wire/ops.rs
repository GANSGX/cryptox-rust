//! Коды операций.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
#[repr(i32)]
pub enum ClientWireOp {
    Unspecified = 0,
    StartLogin = 1,
    FinishLogin = 2,
    StartRegister = 3,
    FinishRegister = 4,
    StartPasswordReset = 5,
    FinishPasswordReset = 6,
    CheckUsername = 7,
    SsoLogin = 8,
    GetState = 20,
    SearchDirectory = 21,
    FetchChatKeys = 22,
    PublishChatKey = 23,
    SendChatMessage = 24,
    FetchChatHistory = 25,
    MarkChatRead = 26,
    EditChatMessage = 27,
    DeleteChatMessage = 28,
    UploadMediaChunk = 29,
    FetchMediaChunks = 30,
    DiscardMediaUpload = 31,
    FetchPrivateData = 32,
    StorePrivateData = 33,
    FetchKeyLog = 34,
    AuditKeyLog = 35,
    ListDevices = 36,
    EndDevice = 37,
    EndOtherDevices = 38,
    ChangeDisplayName = 39,
    StartPasswordChange = 40,
    FinishPasswordChange = 41,
    FetchLoginNotices = 42,
    ConfirmLogin = 43,
}

impl ClientWireOp {
    /// `None` для неизвестного кода.
    #[must_use]
    pub fn try_from_proto(value: i32) -> Option<Self> {
        Self::try_from(value).ok()
    }

    /// Имя для метрик и трассировки. Менять нельзя: по нему хранится история измерений.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unspecified | Self::SsoLogin => "other",
            Self::StartLogin => "login_start",
            Self::FinishLogin => "login_finish",
            Self::StartRegister => "register_start",
            Self::FinishRegister => "register_finish",
            Self::StartPasswordReset => "reset_start",
            Self::FinishPasswordReset => "reset_finish",
            Self::CheckUsername => "check_username",
            Self::GetState => "get_state",
            Self::SearchDirectory => "search_people",
            Self::FetchChatKeys => "chat_keys_fetch",
            Self::PublishChatKey => "chat_key_publish",
            Self::SendChatMessage => "message_send",
            Self::FetchChatHistory => "history_fetch",
            Self::MarkChatRead => "mark_read",
            Self::EditChatMessage => "message_edit",
            Self::DeleteChatMessage => "message_delete",
            Self::UploadMediaChunk => "media_upload",
            Self::FetchMediaChunks => "media_fetch",
            Self::DiscardMediaUpload => "media_discard",
            Self::FetchPrivateData => "private_data_fetch",
            Self::StorePrivateData => "private_data_store",
            Self::FetchKeyLog => "key_log_fetch",
            Self::AuditKeyLog => "key_log_audit",
            Self::ListDevices => "devices_list",
            Self::EndDevice => "device_end",
            Self::EndOtherDevices => "devices_end_others",
            Self::ChangeDisplayName => "name_change",
            Self::StartPasswordChange => "password_change_start",
            Self::FinishPasswordChange => "password_change_finish",
            Self::FetchLoginNotices => "login_notices_fetch",
            Self::ConfirmLogin => "login_confirm",
        }
    }

    /// Доступна ли операция без входа.
    #[must_use]
    pub const fn is_public(self) -> bool {
        matches!(
            self,
            Self::StartLogin
                | Self::FinishLogin
                | Self::StartRegister
                | Self::FinishRegister
                | Self::StartPasswordReset
                | Self::FinishPasswordReset
                | Self::CheckUsername
                | Self::SsoLogin
        )
    }
}

/// Чем пользователь подтверждает вход.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, prost::Enumeration)]
#[repr(i32)]
pub enum CredentialKind {
    Password = 0,
    RecoveryKey = 1,
}

impl CredentialKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::RecoveryKey => "recovery",
        }
    }
}
