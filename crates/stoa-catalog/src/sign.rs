use std::{env, fs, io::Write, path::Path};

use minisign::{KeyPair, SecretKeyBox};
use stoa_engine::catalog::SIGNATURE_HEADER;

use crate::Result;

const MIN_PASSWORD: usize = 12;

pub fn sign(json: &[u8], serial: u64, key: &str, password: &str) -> Result<Vec<u8>> {
    let key = SecretKeyBox::from_string(key)?.into_secret_key(Some(password.to_string()))?;
    let header = SIGNATURE_HEADER.strip_prefix("untrusted comment: ");
    let trusted = format!("serial {serial}");
    let signature = minisign::sign(None, &key, json, Some(&trusted), header)?.to_string();
    let mut out = signature.trim_end().as_bytes().to_vec();
    out.push(b'\n');
    out.extend_from_slice(json);
    Ok(out)
}

pub fn keygen(name: &str, dir: &Path) -> Result<()> {
    let password = env::var("STOA_SIGNING_PASSWORD")?;
    if password.chars().count() < MIN_PASSWORD {
        return Err(format!("the password needs at least {MIN_PASSWORD} characters").into());
    }
    let pair = KeyPair::generate_encrypted_keypair(Some(password))?;
    let secret = pair
        .sk
        .to_box(Some(&format!("Stoa Hub {name} secret key")))?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(dir.join(format!("{name}.key")))?;
    file.write_all(secret.to_string().as_bytes())?;
    file.sync_all()?;
    fs::write(
        dir.join(format!("{name}.pub")),
        pair.pk.to_box()?.to_string(),
    )?;
    println!("Wrote {name}.key and {name}.pub to {}", dir.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stoa_engine::catalog::open_with;

    #[test]
    fn signed_catalog_opens_and_wrong_password_fails() {
        let password = "a test password";
        let pair = KeyPair::generate_encrypted_keypair(Some(password.into())).unwrap();
        let secret = pair.sk.to_box(None).unwrap().to_string();
        let public = pair.pk.to_box().unwrap().to_string();
        let json = br#"{"schema":1,"serial":3,"generated":"now","apps":[]}"#;
        let signed = sign(json, 3, &secret, password).unwrap();
        assert_eq!(open_with(&signed, &[&public]).unwrap().serial, 3);
        assert!(sign(json, 3, &secret, "another password").is_err());
    }
}
