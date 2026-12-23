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
}

impl ClientWireOp {
    /// `None` для неизвестного кода.
    #[must_use]
    pub fn try_from_proto(value: i32) -> Option<Self> {
        Self::try_from(value).ok()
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
