use std::{
    ffi::c_void,
    ptr,
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use windows::Win32::{
    Foundation::ERROR_NOT_FOUND,
    Networking::WinHttp::*,
    Security::{
        Credentials::{
            CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
            CredReadW, CredWriteW,
        },
        Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
    },
};
use windows::core::{HRESULT, PCWSTR, PWSTR, w};

pub const CLIENT_ID: &str = "1538505326641414154";
const REDIRECT: &str = "http://127.0.0.1/aeziol-discord-oauth";
const MAX_CREDENTIAL: usize = 2560;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AuthError {
    Network,
    Consent,
    Storage,
    Failed,
}

#[derive(Serialize, Deserialize)]
pub struct Tokens {
    pub access: String,
    pub refresh: String,
    expires_at: u64,
}

impl Tokens {
    pub fn needs_refresh(&self) -> bool {
        self.expires_at <= now().saturating_add(60)
    }

    pub fn load() -> Result<Option<Self>, AuthError> {
        let mut credential = ptr::null_mut();
        let result =
            unsafe { CredReadW(credential_key(), CRED_TYPE_GENERIC, None, &mut credential) };
        if let Err(error) = result {
            return if error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) {
                Ok(None)
            } else {
                Err(AuthError::Storage)
            };
        }
        let Some(record) = (unsafe { credential.as_ref() }) else {
            return Err(AuthError::Storage);
        };
        let length = record.CredentialBlobSize as usize;
        let result = if (1..=MAX_CREDENTIAL).contains(&length) && !record.CredentialBlob.is_null() {
            let bytes = unsafe { std::slice::from_raw_parts(record.CredentialBlob, length) };
            serde_json::from_slice::<Self>(bytes)
                .map_err(|_| AuthError::Storage)
                .and_then(|token| {
                    if token.access.is_empty() || token.refresh.is_empty() {
                        return Err(AuthError::Storage);
                    }
                    Ok(Some(token))
                })
        } else {
            Err(AuthError::Storage)
        };
        unsafe { CredFree(credential.cast()) };
        result
    }

    pub fn save(&self) -> Result<(), AuthError> {
        let mut bytes = serde_json::to_vec(self).map_err(|_| AuthError::Storage)?;
        if bytes.len() > MAX_CREDENTIAL {
            return Err(AuthError::Storage);
        }
        let record = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(credential_key().as_ptr() as *mut _),
            CredentialBlobSize: bytes.len() as u32,
            CredentialBlob: bytes.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(w!("Aeziol").as_ptr() as *mut _),
            ..Default::default()
        };
        unsafe { CredWriteW(&record, 0) }.map_err(|_| AuthError::Storage)
    }

    pub fn forget() -> Result<(), AuthError> {
        match unsafe { CredDeleteW(credential_key(), CRED_TYPE_GENERIC, None) } {
            Ok(()) => Ok(()),
            Err(error) if error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) => Ok(()),
            Err(_) => Err(AuthError::Storage),
        }
    }
}

fn credential_key() -> PCWSTR {
    w!("Aeziol/Rust/DiscordOAuth")
}

pub struct Pkce {
    verifier: String,
    pub challenge: String,
}

impl Pkce {
    pub fn new() -> Result<Self, AuthError> {
        let mut nonce = [0; 32];
        unsafe { BCryptGenRandom(None, &mut nonce, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
            .ok()
            .map_err(|_| AuthError::Failed)?;
        let verifier = URL_SAFE_NO_PAD.encode(nonce);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Ok(Self {
            verifier,
            challenge,
        })
    }

    pub async fn exchange(self, code: String) -> Result<Tokens, AuthError> {
        let body = form(&[
            ("grant_type", "authorization_code"),
            ("client_id", CLIENT_ID),
            ("code", &code),
            ("redirect_uri", REDIRECT),
            ("code_verifier", &self.verifier),
        ]);
        tokio::task::spawn_blocking(move || post(body, None))
            .await
            .map_err(|_| AuthError::Failed)?
    }
}

pub async fn refresh(token: &str) -> Result<Tokens, AuthError> {
    let token = token.to_owned();
    let body = form(&[
        ("grant_type", "refresh_token"),
        ("client_id", CLIENT_ID),
        ("refresh_token", &token),
    ]);
    tokio::task::spawn_blocking(move || post(body, Some(token)))
        .await
        .map_err(|_| AuthError::Failed)?
}

fn form(values: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(values.iter().copied())
        .finish()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

struct Internet(*mut c_void);

impl Internet {
    fn new(raw: *mut c_void) -> Result<Self, AuthError> {
        if raw.is_null() {
            Err(AuthError::Network)
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Internet {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

#[derive(Deserialize)]
struct Grant {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

fn post(body: String, previous_refresh: Option<String>) -> Result<Tokens, AuthError> {
    // All handles and request buffers are owned by this blocking worker. TLS and proxy
    // policy come from Windows; this credential-bearing request never follows redirects.
    unsafe {
        let session = Internet::new(WinHttpOpen(
            w!("Aeziol"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 4_000, 4_000, 4_000, 4_000)
            .map_err(|_| AuthError::Network)?;
        let origin = Internet::new(WinHttpConnect(session.0, w!("discord.com"), 443, 0))?;
        let request = Internet::new(WinHttpOpenRequest(
            origin.0,
            w!("POST"),
            w!("/api/oauth2/token"),
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()),
        )
        .map_err(|_| AuthError::Network)?;
        let header: Vec<u16> = "Content-Type: application/x-www-form-urlencoded\r\n"
            .encode_utf16()
            .collect();
        let count = body.len() as u32;
        WinHttpSendRequest(
            request.0,
            Some(&header),
            Some(body.as_ptr().cast()),
            count,
            count,
            0,
        )
        .map_err(|_| AuthError::Network)?;
        WinHttpReceiveResponse(request.0, ptr::null_mut()).map_err(|_| AuthError::Network)?;
        let mut status = 0u32;
        let mut status_size = 4;
        let mut header_index = 0;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast()),
            &mut status_size,
            &mut header_index,
        )
        .map_err(|_| AuthError::Network)?;
        if status == 429 || status >= 500 {
            return Err(AuthError::Network);
        }
        if !(200..300).contains(&status) {
            return Err(AuthError::Consent);
        }
        let mut data = Vec::new();
        let mut chunk = [0u8; 2048];
        loop {
            let mut read = 0;
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut read,
            )
            .map_err(|_| AuthError::Network)?;
            if read == 0 {
                break;
            }
            if data.len() + read as usize > 32 * 1024 {
                return Err(AuthError::Failed);
            }
            data.extend_from_slice(&chunk[..read as usize]);
        }
        let grant: Grant = serde_json::from_slice(&data).map_err(|_| AuthError::Failed)?;
        let refresh = grant
            .refresh_token
            .or(previous_refresh)
            .filter(|token| !token.is_empty())
            .ok_or(AuthError::Failed)?;
        if grant.access_token.is_empty() || grant.expires_in == 0 {
            return Err(AuthError::Failed);
        }
        Ok(Tokens {
            access: grant.access_token,
            refresh,
            expires_at: now().saturating_add(grant.expires_in),
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pkce_is_s256_for_a_url_safe_high_entropy_verifier() {
        let value = super::Pkce::new().ok().unwrap();
        assert_eq!(value.verifier.len(), 43);
        assert!(
            value
                .verifier
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        );
        assert_eq!(
            value.challenge,
            super::URL_SAFE_NO_PAD.encode(super::Sha256::digest(value.verifier.as_bytes()))
        );
    }
    use super::{Digest, Engine};
}
