//! Local secret storage.
//!
//! The Gemini key, the optional OpenAI-compatible speech provider key and the
//! optional cloud AI key are kept in the Windows Credential Manager (a generic
//! credential per secret, scoped to the current Windows user), not in
//! `settings.json`. Keys are never returned in full to the UI: only
//! "configured" and a short hint (last four characters) are exposed.

pub const TARGET: &str = "Sollstice";
/// Shared credential target used by the oldest builds before the rebrand.
pub const LEGACY_TARGET: &str = "Sitem";
/// Prefix of the per-secret targets used before the rebrand.
pub const LEGACY_PREFIX: &str = "Sitem";
pub const GEMINI_KEY_NAME: &str = "gemini_api_key";
/// Optional OpenAI-compatible speech provider key (used for cloud STT and TTS).
pub const OPENAI_KEY_NAME: &str = "openai_api_key";
/// Optional cloud AI provider key. Stored under the same credential target,
/// so the key never appears in settings.json, exports or logs.
pub const CLOUD_KEY_NAME: &str = "cloud_api_key";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct SecretStatus {
    pub configured: bool,
    pub hint: Option<String>,
}

/// Check the basic shape of an API key without echoing it.
pub fn clean_api_key(raw: &str) -> Result<String, String> {
    let key = raw.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    if key.is_empty() {
        return Err("Paste a Gemini API key first.".into());
    }
    if key.len() > 400 || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("That does not look like a Gemini API key. Paste the key exactly as Google AI Studio shows it.".into());
    }
    Ok(key.to_string())
}

pub fn hint_for(key: &str) -> String {
    let count = key.chars().count();
    if count >= 8 {
        let tail: String = key.chars().skip(count - 4).collect();
        format!("••••{tail}")
    } else {
        "••••".into()
    }
}

/// Windows Credential Manager target name for one Sollstice secret. Generic
/// credentials are keyed by target name, so every secret gets its own target
/// (`Sollstice:<name>`); a shared target would make one secret overwrite another.
pub fn credential_target(name: &str) -> String {
    format!("{TARGET}:{name}")
}

/// Credential target name used for `name` by builds before the rebrand
/// (`Sitem:<name>`). Only read for migration; new writes always use the new name.
pub fn legacy_credential_target(name: &str) -> String {
    format!("{LEGACY_PREFIX}:{name}")
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::ptr;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn error_text(code: u32) -> String {
        match code {
            1168 => "The credential was not found.".into(),
            _ => format!("Windows Credential Manager error {code}."),
        }
    }

    /// Read one generic credential: (user name, secret bytes).
    fn read_target(target: &str) -> Result<Option<(String, Vec<u8>)>, String> {
        let target_w = wide(target);
        let mut cred: *mut CREDENTIALW = ptr::null_mut();
        let ok = unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code == 1168 {
                return Ok(None);
            }
            return Err(error_text(code));
        }
        if cred.is_null() {
            return Ok(None);
        }
        let result = unsafe {
            let c = &*cred;
            let user = if c.UserName.is_null() {
                String::new()
            } else {
                let mut len = 0usize;
                while len < 1024 && *c.UserName.add(len) != 0 {
                    len += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(c.UserName, len))
            };
            let bytes = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
            };
            (user, bytes)
        };
        unsafe { CredFree(cred as *const _) };
        Ok(Some(result))
    }

    fn write_target(target: &str, user_name: &str, value: &str) -> Result<(), String> {
        let mut blob = value.as_bytes().to_vec();
        let size = u32::try_from(blob.len()).map_err(|_| "That key is too long.".to_string())?;
        if size > 2560 {
            return Err("That key is too long for Windows Credential Manager.".into());
        }
        let mut target_w = wide(target);
        let mut user_w = wide(user_name);
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target_w.as_mut_ptr(),
            Comment: ptr::null_mut(),
            LastWritten: Default::default(),
            CredentialBlobSize: size,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: ptr::null_mut(),
            TargetAlias: ptr::null_mut(),
            UserName: user_w.as_mut_ptr(),
        };
        let ok = unsafe { CredWriteW(&cred as *const CREDENTIALW, 0) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            return Err(format!(
                "Could not save the key in Windows Credential Manager (error {code})."
            ));
        }
        Ok(())
    }

    fn delete_target(target: &str) -> Result<(), String> {
        let target_w = wide(target);
        let ok = unsafe { CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code != 1168 {
                return Err(error_text(code));
            }
        }
        Ok(())
    }

    fn decode(bytes: Vec<u8>) -> Result<String, String> {
        String::from_utf8(bytes).map_err(|_| "The stored credential could not be read.".to_string())
    }

    pub fn set(name: &str, value: &str) -> Result<(), String> {
        write_target(&credential_target(name), name, value)
    }

    pub fn get(name: &str) -> Result<Option<String>, String> {
        let target = credential_target(name);
        if let Some((_, bytes)) = read_target(&target)? {
            return Ok(Some(decode(bytes)?));
        }
        // Migration from the earlier brand: per-secret targets were named
        // `Sitem:<name>`. Adopt the value under the new target and only then
        // drop the old entry, so a failed write can never lose the key.
        let legacy = legacy_credential_target(name);
        if let Some((_, bytes)) = read_target(&legacy)? {
            let text = decode(bytes)?;
            write_target(&target, name, &text).map_err(|e| {
                format!("Could not save the stored key under the new name: {e}. The older entry was kept.")
            })?;
            let _ = delete_target(&legacy);
            return Ok(Some(text));
        }
        // Migration from the oldest builds, which kept one credential under the
        // shared target `Sitem` and stored only the key name as the user name.
        if let Some((user, bytes)) = read_target(LEGACY_TARGET)? {
            if user == name {
                let text = decode(bytes)?;
                write_target(&target, name, &text).map_err(|e| {
                    format!("Could not save the stored key under the new name: {e}. The older entry was kept.")
                })?;
                let _ = delete_target(LEGACY_TARGET);
                return Ok(Some(text));
            }
        }
        Ok(None)
    }

    pub fn delete(name: &str) -> Result<(), String> {
        delete_target(&credential_target(name))?;
        // Remove legacy entries too, but a shared entry only when it belongs to
        // this name, so deleting one secret never removes another.
        let legacy = legacy_credential_target(name);
        let _ = delete_target(&legacy);
        if let Some((user, _)) = read_target(LEGACY_TARGET)? {
            if user == name {
                delete_target(LEGACY_TARGET)?;
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn legacy_brand_credentials_are_adopted_and_removed() {
            let name = format!("sollstice_legacy_test_{}", uuid::Uuid::new_v4());
            // Per-secret legacy target `Sitem:<name>`.
            let legacy = legacy_credential_target(&name);
            write_target(&legacy, &name, "legacy-value").unwrap();
            assert_eq!(get(&name).unwrap().as_deref(), Some("legacy-value"));
            assert!(read_target(&credential_target(&name)).unwrap().is_some());
            assert!(read_target(&legacy).unwrap().is_none());
            delete(&name).unwrap();
            // Shared legacy target `Sitem`, with the key name as user name.
            write_target(LEGACY_TARGET, &name, "shared-value").unwrap();
            assert_eq!(get(&name).unwrap().as_deref(), Some("shared-value"));
            assert!(read_target(LEGACY_TARGET).unwrap().is_none());
            delete(&name).unwrap();
        }
    }
}

#[cfg(not(windows))]
mod platform {
    // Sollstice v0.1 targets Windows. Other platforms keep no persistent secret store.
    pub fn set(_name: &str, _value: &str) -> Result<(), String> {
        Err("Secure key storage uses Windows Credential Manager. This platform does not have a secret store yet.".into())
    }
    pub fn get(_name: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    pub fn delete(_name: &str) -> Result<(), String> {
        Ok(())
    }
}

pub fn store_gemini_key(raw: &str) -> Result<SecretStatus, String> {
    let key = clean_api_key(raw)?;
    platform::set(GEMINI_KEY_NAME, &key)?;
    Ok(SecretStatus {
        configured: true,
        hint: Some(hint_for(&key)),
    })
}

pub fn gemini_key() -> Result<Option<String>, String> {
    platform::get(GEMINI_KEY_NAME)
}

pub fn gemini_status() -> SecretStatus {
    match gemini_key() {
        Ok(Some(key)) if !key.trim().is_empty() => SecretStatus {
            configured: true,
            hint: Some(hint_for(&key)),
        },
        _ => SecretStatus {
            configured: false,
            hint: None,
        },
    }
}

pub fn clear_gemini_key() -> Result<SecretStatus, String> {
    platform::delete(GEMINI_KEY_NAME)?;
    Ok(SecretStatus::default())
}

/// Validate an OpenAI-compatible speech provider key without echoing it.
pub fn clean_voice_provider_key(raw: &str) -> Result<String, String> {
    let key = raw.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    if key.is_empty() {
        return Err("Paste the speech provider's API key first.".into());
    }
    if key.len() > 400 || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(
            "That does not look like an API key. Paste the key exactly as the provider shows it."
                .into(),
        );
    }
    Ok(key.to_string())
}

pub fn store_openai_key(raw: &str) -> Result<SecretStatus, String> {
    let key = clean_voice_provider_key(raw)?;
    platform::set(OPENAI_KEY_NAME, &key)?;
    Ok(SecretStatus {
        configured: true,
        hint: Some(hint_for(&key)),
    })
}

pub fn openai_key() -> Result<Option<String>, String> {
    platform::get(OPENAI_KEY_NAME)
}

pub fn openai_status() -> SecretStatus {
    match openai_key() {
        Ok(Some(key)) if !key.trim().is_empty() => SecretStatus {
            configured: true,
            hint: Some(hint_for(&key)),
        },
        _ => SecretStatus {
            configured: false,
            hint: None,
        },
    }
}

pub fn clear_openai_key() -> Result<SecretStatus, String> {
    platform::delete(OPENAI_KEY_NAME)?;
    Ok(SecretStatus::default())
}

/// Move an API key that an older build stored in `settings.json` into Windows
/// Credential Manager. Returns `true` when the legacy value was stored. An
/// existing saved key wins, so a stale legacy value never replaces it.
pub fn adopt_legacy_openai_key(raw: &str) -> Result<bool, String> {
    if raw.trim().is_empty() {
        return Ok(false);
    }
    if openai_status().configured {
        return Ok(false);
    }
    let key = clean_voice_provider_key(raw)?;
    platform::set(OPENAI_KEY_NAME, &key)?;
    Ok(true)
}

pub fn clean_cloud_api_key(raw: &str) -> Result<String, String> {
    let key = raw.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    if key.is_empty() {
        return Err("Paste the cloud provider's API key first.".into());
    }
    if key.len() > 400 || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(
            "That does not look like an API key. Paste the key exactly as the provider shows it."
                .into(),
        );
    }
    Ok(key.to_string())
}

pub fn store_cloud_key(raw: &str) -> Result<SecretStatus, String> {
    let key = clean_cloud_api_key(raw)?;
    platform::set(CLOUD_KEY_NAME, &key)?;
    Ok(SecretStatus {
        configured: true,
        hint: Some(hint_for(&key)),
    })
}

pub fn cloud_key() -> Result<Option<String>, String> {
    platform::get(CLOUD_KEY_NAME)
}

pub fn cloud_status() -> SecretStatus {
    match cloud_key() {
        Ok(Some(key)) if !key.trim().is_empty() => SecretStatus {
            configured: true,
            hint: Some(hint_for(&key)),
        },
        _ => SecretStatus {
            configured: false,
            hint: None,
        },
    }
}

pub fn clear_cloud_key() -> Result<SecretStatus, String> {
    platform::delete(CLOUD_KEY_NAME)?;
    Ok(SecretStatus::default())
}

// ---------------------------------------------------------------------------
// MCP server tokens
// ---------------------------------------------------------------------------

fn valid_mcp_id(id: &str) -> bool {
    let count = id.chars().count();
    (2..=20).contains(&count)
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Credential Manager user name for an MCP server token.
pub fn mcp_credential_name(id: &str) -> String {
    format!("mcp_{id}")
}

/// Check the shape of an MCP token without echoing it. Tokens are sent only in
/// the configured header to the configured server URL.
pub fn clean_mcp_token(raw: &str) -> Result<String, String> {
    let token = raw.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    if token.is_empty() {
        return Err("Paste the token or API key first.".into());
    }
    if token.len() > 2400 || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("That does not look like a token. Paste it exactly as the server's documentation shows it, without spaces or line breaks.".into());
    }
    Ok(token.to_string())
}

pub fn store_mcp_token(id: &str, raw: &str) -> Result<SecretStatus, String> {
    if !valid_mcp_id(id) {
        return Err("Invalid MCP server id.".into());
    }
    let token = clean_mcp_token(raw)?;
    platform::set(&mcp_credential_name(id), &token)?;
    Ok(SecretStatus {
        configured: true,
        hint: Some(hint_for(&token)),
    })
}

pub fn mcp_token(id: &str) -> Result<Option<String>, String> {
    if !valid_mcp_id(id) {
        return Ok(None);
    }
    platform::get(&mcp_credential_name(id))
}

pub fn mcp_token_status(id: &str) -> SecretStatus {
    match mcp_token(id) {
        Ok(Some(token)) if !token.trim().is_empty() => SecretStatus {
            configured: true,
            hint: Some(hint_for(&token)),
        },
        _ => SecretStatus::default(),
    }
}

pub fn clear_mcp_token(id: &str) -> Result<SecretStatus, String> {
    if !valid_mcp_id(id) {
        return Err("Invalid MCP server id.".into());
    }
    platform::delete(&mcp_credential_name(id))?;
    Ok(SecretStatus::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_keys_are_validated_and_trimmed() {
        assert_eq!(clean_api_key("  AIza-test-key  ").unwrap(), "AIza-test-key");
        assert_eq!(clean_api_key("\"AIza-quoted\"").unwrap(), "AIza-quoted");
        assert!(clean_api_key("").is_err());
        assert!(clean_api_key("has space").is_err());
        assert!(clean_api_key(&"x".repeat(500)).is_err());
    }

    #[test]
    fn hints_show_only_the_last_four_characters() {
        assert_eq!(hint_for("AIzaSyExample1234"), "••••1234");
        assert_eq!(hint_for("short"), "••••");
    }

    #[test]
    fn speech_provider_keys_are_validated_and_trimmed() {
        assert_eq!(
            clean_voice_provider_key("  sk-test-key  ").unwrap(),
            "sk-test-key"
        );
        assert_eq!(
            clean_voice_provider_key("\"sk-quoted\"").unwrap(),
            "sk-quoted"
        );
        assert!(clean_voice_provider_key("").is_err());
        assert!(clean_voice_provider_key("has space").is_err());
        assert!(clean_voice_provider_key(&"x".repeat(500)).is_err());
    }

    #[test]
    fn mcp_tokens_are_validated_and_trimmed() {
        assert_eq!(clean_mcp_token("  tok_abc123  ").unwrap(), "tok_abc123");
        assert_eq!(clean_mcp_token("\"tok-quoted\"").unwrap(), "tok-quoted");
        assert!(clean_mcp_token("").is_err());
        assert!(clean_mcp_token("two words").is_err());
        assert!(clean_mcp_token(&"x".repeat(2500)).is_err());
        assert!(store_mcp_token("../bad", "tok").is_err());
        assert_eq!(mcp_credential_name("words"), "mcp_words");
    }

    #[cfg(windows)]
    #[test]
    fn credential_manager_round_trip() {
        let name = format!("sollstice_unit_test_{}", uuid::Uuid::new_v4());
        platform::set(&name, "secret-value-☕").unwrap();
        assert_eq!(
            platform::get(&name).unwrap().as_deref(),
            Some("secret-value-☕")
        );
        platform::delete(&name).unwrap();
        assert!(platform::get(&name).unwrap().is_none());
    }

    #[cfg(windows)]
    #[test]
    fn credential_manager_secrets_are_isolated() {
        // Two throwaway names prove that each secret has its own target and
        // that deleting one never removes the other. Real keys are untouched.
        let a = format!("sollstice_unit_test_a_{}", uuid::Uuid::new_v4());
        let b = format!("sollstice_unit_test_b_{}", uuid::Uuid::new_v4());
        assert_ne!(credential_target(&a), credential_target(&b));
        platform::set(&a, "alpha-secret").unwrap();
        platform::set(&b, "beta-secret").unwrap();
        assert_eq!(platform::get(&a).unwrap().as_deref(), Some("alpha-secret"));
        assert_eq!(platform::get(&b).unwrap().as_deref(), Some("beta-secret"));
        platform::delete(&a).unwrap();
        assert!(platform::get(&a).unwrap().is_none());
        assert_eq!(platform::get(&b).unwrap().as_deref(), Some("beta-secret"));
        platform::delete(&b).unwrap();
        assert!(platform::get(&b).unwrap().is_none());
    }

    #[test]
    fn credential_names_are_distinct_per_secret() {
        assert_eq!(
            credential_target(GEMINI_KEY_NAME),
            "Sollstice:gemini_api_key"
        );
        assert_eq!(
            credential_target(OPENAI_KEY_NAME),
            "Sollstice:openai_api_key"
        );
        assert_eq!(credential_target(CLOUD_KEY_NAME), "Sollstice:cloud_api_key");
        assert_eq!(
            credential_target(&mcp_credential_name("words")),
            "Sollstice:mcp_words"
        );
        // Old target names are only read for migration; new writes use Sollstice.
        assert_eq!(
            legacy_credential_target(GEMINI_KEY_NAME),
            "Sitem:gemini_api_key"
        );
        assert_eq!(legacy_credential_target("mcp_words"), "Sitem:mcp_words");
        assert_eq!(LEGACY_TARGET, "Sitem");
        assert_ne!(TARGET, LEGACY_TARGET);
    }
}
