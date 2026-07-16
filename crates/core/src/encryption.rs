//! Шифрование для StalkDB

use crate::error::{Result, StalkDBError};
use ring::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};

/// Менеджер шифрования
pub struct EncryptionManager {
    key: Vec<u8>,
    algorithm: EncryptionAlgorithm,
}

/// Алгоритм шифрования
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncryptionAlgorithm {
    AES256GCM,
    ChaCha20Poly1305,
}

fn aead_algorithm(algorithm: EncryptionAlgorithm) -> &'static aead::Algorithm {
    match algorithm {
        EncryptionAlgorithm::AES256GCM => &aead::AES_256_GCM,
        EncryptionAlgorithm::ChaCha20Poly1305 => &aead::CHACHA20_POLY1305,
    }
}

fn sealing_key(key: &[u8], algorithm: EncryptionAlgorithm) -> Result<LessSafeKey> {
    let unbound = UnboundKey::new(aead_algorithm(algorithm), key).map_err(|_| {
        StalkDBError::Security("invalid encryption key for selected algorithm".to_string())
    })?;
    Ok(LessSafeKey::new(unbound))
}

impl EncryptionManager {
    /// Создать новый менеджер шифрования
    pub fn new(key: &[u8], algorithm: EncryptionAlgorithm) -> Result<Self> {
        let required_len = match algorithm {
            EncryptionAlgorithm::AES256GCM => 32,
            EncryptionAlgorithm::ChaCha20Poly1305 => 32,
        };

        if key.len() != required_len {
            return Err(StalkDBError::InvalidArgument(format!(
                "Key must be {} bytes for {:?}",
                required_len, algorithm
            )));
        }

        Ok(Self {
            key: key.to_vec(),
            algorithm,
        })
    }

    /// Зашифровать данные (формат: nonce || ciphertext+tag)
    pub fn encrypt(&self, data: &[u8]) -> Result<Vec<u8>> {
        let key = sealing_key(&self.key, self.algorithm)?;
        let mut nonce_bytes = [0u8; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce_bytes)
            .map_err(|_| StalkDBError::Security("failed to generate nonce".to_string()))?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);

        let mut buffer = data.to_vec();
        key.seal_in_place_append_tag(nonce, Aad::empty(), &mut buffer)
            .map_err(|_| StalkDBError::Security("encryption failed".to_string()))?;

        let mut output = nonce_bytes.to_vec();
        output.extend_from_slice(&buffer);
        Ok(output)
    }

    /// Расшифровать данные
    pub fn decrypt(&self, encrypted: &[u8]) -> Result<Vec<u8>> {
        let algo = aead_algorithm(self.algorithm);
        let min_len = NONCE_LEN + algo.tag_len();
        if encrypted.len() < min_len {
            return Err(StalkDBError::InvalidArgument(
                "ciphertext is too short".to_string(),
            ));
        }

        let (nonce_bytes, ciphertext) = encrypted.split_at(NONCE_LEN);
        let nonce = Nonce::try_assume_unique_for_key(nonce_bytes)
            .map_err(|_| StalkDBError::InvalidArgument("invalid nonce".to_string()))?;

        let key = sealing_key(&self.key, self.algorithm)?;
        let mut buffer = ciphertext.to_vec();
        let plaintext = key
            .open_in_place(nonce, Aad::empty(), &mut buffer)
            .map_err(|_| StalkDBError::Security("decryption failed".to_string()))?;

        Ok(plaintext.to_vec())
    }

    /// Зашифровать данные для хранения на диске
    pub fn encrypt_at_rest(&self, data: &[u8]) -> Result<Vec<u8>> {
        self.encrypt(data)
    }

    /// Расшифровать данные с диска
    pub fn decrypt_at_rest(&self, encrypted: &[u8]) -> Result<Vec<u8>> {
        self.decrypt(encrypted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_key() -> Vec<u8> {
        vec![0x42u8; 32]
    }

    #[test]
    fn test_encryption_manager_create() {
        let manager = EncryptionManager::new(&test_key(), EncryptionAlgorithm::AES256GCM);
        assert!(manager.is_ok());
    }

    #[test]
    fn test_encryption_invalid_key_length() {
        let key = vec![0u8; 16];
        let manager = EncryptionManager::new(&key, EncryptionAlgorithm::AES256GCM);
        assert!(manager.is_err());
    }

    #[test]
    fn test_aes256_encrypt_decrypt_roundtrip() {
        let manager = EncryptionManager::new(&test_key(), EncryptionAlgorithm::AES256GCM).unwrap();
        let data = b"test data for aes-gcm";

        let encrypted = manager.encrypt(data).unwrap();
        assert_ne!(encrypted, data);
        assert!(encrypted.len() > data.len());

        let decrypted = manager.decrypt(&encrypted).unwrap();
        assert_eq!(decrypted, data);
    }

    #[test]
    fn test_chacha20_encrypt_decrypt_roundtrip() {
        let manager =
            EncryptionManager::new(&test_key(), EncryptionAlgorithm::ChaCha20Poly1305).unwrap();
        let data = b"test data for chacha20-poly1305";

        let encrypted = manager.encrypt(data).unwrap();
        assert_ne!(encrypted, data);

        let decrypted = manager.decrypt(&encrypted).unwrap();
        assert_eq!(decrypted, data);
    }

    #[test]
    fn test_decrypt_tampered_ciphertext_fails() {
        let manager = EncryptionManager::new(&test_key(), EncryptionAlgorithm::AES256GCM).unwrap();
        let mut encrypted = manager.encrypt(b"secret").unwrap();
        let last = encrypted.len() - 1;
        encrypted[last] ^= 0xFF;
        assert!(manager.decrypt(&encrypted).is_err());
    }
}
