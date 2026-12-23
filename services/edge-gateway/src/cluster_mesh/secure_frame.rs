//! Зашифрованный и подписанный кадр между узлами с защитой от повтора.

use super::{MAX_RPC_CLOCK_SKEW_MS, MAX_RPC_REPLAY_CACHE_ENTRIES, RpcMeshError};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use cryptox_proto::{MessageId, NONCE_LEN, ZeroTrustRpcFrameProto};
use dashmap::DashMap;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use prost::Message;
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};

/// Ключи Zero-Trust аутентификации и шифрования внутреннего кластера микросервисов.
#[derive(Clone)]
pub struct ZeroTrustClusterKeys {
    cluster_aead_key: [u8; 32],
    node_signing_key: SigningKey,
    node_verifying_key: VerifyingKey,
}

impl ZeroTrustClusterKeys {
    #[must_use]
    pub fn generate() -> Self {
        let mut aead_key = [0u8; 32];
        let mut sk_bytes = [0u8; 32];
        OsRng.fill_bytes(&mut aead_key);
        OsRng.fill_bytes(&mut sk_bytes);
        let node_signing_key = SigningKey::from_bytes(&sk_bytes);
        let node_verifying_key = node_signing_key.verifying_key();
        Self {
            cluster_aead_key: aead_key,
            node_signing_key,
            node_verifying_key,
        }
    }

    #[must_use]
    pub const fn cluster_aead_key(&self) -> &[u8; 32] {
        &self.cluster_aead_key
    }
}

/// Зашифрованный и подписанный внутренний RPC-конверт для связи между узлами кластера по TCP.
#[derive(Clone, Serialize, Deserialize)]
pub struct ZeroTrustRpcFrame {
    pub request_id: [u8; 16],
    pub timestamp_ms: u64,
    pub target_service: String,
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
    pub ed25519_signature: Vec<u8>,
}

impl ZeroTrustRpcFrame {
    #[must_use]
    fn canonical_aad(request_id: &[u8; 16], timestamp_ms: u64, target_service: &str) -> Vec<u8> {
        let mut aad = Vec::with_capacity(64 + target_service.len());
        aad.extend_from_slice(b"cryptox.zerotrust.rpc.v1:");
        aad.extend_from_slice(request_id);
        aad.extend_from_slice(&timestamp_ms.to_le_bytes());
        aad.extend_from_slice(target_service.as_bytes());
        aad
    }

    #[must_use]
    fn signing_transcript(aad: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Vec<u8> {
        let mut buf = Vec::with_capacity(aad.len() + nonce.len() + ciphertext.len());
        buf.extend_from_slice(aad);
        buf.extend_from_slice(nonce);
        buf.extend_from_slice(ciphertext);
        buf
    }

    pub fn seal_frame(
        keys: &ZeroTrustClusterKeys,
        target_service: &str,
        plaintext_payload: &[u8],
        now_ms: u64,
    ) -> Result<Self, RpcMeshError> {
        let req_id = *MessageId::new_v7().as_bytes();
        let aad = Self::canonical_aad(&req_id, now_ms, target_service);
        let mut nonce = vec![0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce);
        let ciphertext = XChaCha20Poly1305::new((&keys.cluster_aead_key).into())
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: plaintext_payload,
                    aad: &aad,
                },
            )
            .map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?;

        let transcript = Self::signing_transcript(&aad, &nonce, &ciphertext);
        let sig: Signature = keys.node_signing_key.sign(&transcript);

        Ok(Self {
            request_id: req_id,
            timestamp_ms: now_ms,
            target_service: target_service.to_string(),
            nonce,
            ciphertext,
            ed25519_signature: sig.to_vec(),
        })
    }

    pub fn open_and_verify(
        &self,
        keys: &ZeroTrustClusterKeys,
        expected_service: &str,
        now_ms: u64,
        replay_cache: Option<&DashMap<[u8; 16], u64>>,
    ) -> Result<Vec<u8>, RpcMeshError> {
        if self.target_service != expected_service {
            return Err(RpcMeshError::ZeroTrustAuthFailed);
        }

        // 1. Защита от Replay-атак и старых пакетов по окну времени
        if now_ms.abs_diff(self.timestamp_ms) > MAX_RPC_CLOCK_SKEW_MS {
            return Err(RpcMeshError::ReplayOrClockSkewDetected);
        }

        if let Some(cache) = replay_cache
            && cache.contains_key(&self.request_id)
        {
            return Err(RpcMeshError::ReplayOrClockSkewDetected);
        }

        // 2. Проверка Ed25519 подписи узла кластера
        let aad = Self::canonical_aad(&self.request_id, self.timestamp_ms, &self.target_service);
        let transcript = Self::signing_transcript(&aad, &self.nonce, &self.ciphertext);
        let sig_bytes: [u8; 64] = self
            .ed25519_signature
            .as_slice()
            .try_into()
            .map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?;
        let signature = Signature::from_bytes(&sig_bytes);

        keys.node_verifying_key
            .verify(&transcript, &signature)
            .map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?;

        // 3. Расшифровка XChaCha20-Poly1305 с проверкой тега Poly1305 и AAD
        if self.nonce.len() != NONCE_LEN {
            return Err(RpcMeshError::ZeroTrustAuthFailed);
        }
        let plaintext = XChaCha20Poly1305::new((&keys.cluster_aead_key).into())
            .decrypt(
                XNonce::from_slice(&self.nonce),
                Payload {
                    msg: &self.ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?;

        // 4. Фиксируем request_id в кэше повторов только ПОСЛЕ успешной крипто-проверки (RFC 4303)
        if let Some(cache) = replay_cache {
            if cache.len() >= MAX_RPC_REPLAY_CACHE_ENTRIES {
                // Старше окна времени повтор отсекает проверка часов, такие записи не нужны
                cache.retain(|_, ts| now_ms.abs_diff(*ts) <= MAX_RPC_CLOCK_SKEW_MS);
                if cache.len() >= MAX_RPC_REPLAY_CACHE_ENTRIES {
                    return Err(RpcMeshError::ReplayOrClockSkewDetected);
                }
            }
            // Из двух одновременных копий кадра пройдет только одна
            if cache.insert(self.request_id, self.timestamp_ms).is_some() {
                return Err(RpcMeshError::ReplayOrClockSkewDetected);
            }
        }

        Ok(plaintext)
    }

    /// Сериализует фрейм в 100% бинарный Protobuf (`ZeroTrustRpcFrameProto` через `prost`).
    #[must_use]
    pub fn to_protobuf_wire(&self) -> Vec<u8> {
        ZeroTrustRpcFrameProto {
            request_id: self.request_id.to_vec(),
            timestamp_ms: self.timestamp_ms,
            target_service: self.target_service.clone(),
            nonce: self.nonce.clone(),
            ciphertext: self.ciphertext.clone(),
            ed25519_signature: self.ed25519_signature.clone(),
        }
        .encode_to_vec()
    }

    /// Декодирует фрейм из бинарного Protobuf (`ZeroTrustRpcFrameProto` через `prost`).
    pub fn from_protobuf_wire(bytes: &[u8]) -> Result<Self, RpcMeshError> {
        let proto =
            ZeroTrustRpcFrameProto::decode(bytes).map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?;
        let request_id: [u8; 16] = proto
            .request_id
            .as_slice()
            .try_into()
            .map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?;
        Ok(Self {
            request_id,
            timestamp_ms: proto.timestamp_ms,
            target_service: proto.target_service,
            nonce: proto.nonce,
            ciphertext: proto.ciphertext,
            ed25519_signature: proto.ed25519_signature,
        })
    }
}
