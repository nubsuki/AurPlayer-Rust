//! Encrypts files with the user's Windows account. Other systems keep them as they are.

#[cfg(windows)]
pub use windows_account::{decrypt, encrypt};

#[cfg(windows)]
mod windows_account {
    use std::{io, slice};

    use windows::Win32::{
        Foundation::{LocalFree, HLOCAL},
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };

    /// Stops Windows from asking the user anything.
    const FLAGS: u32 = CRYPTPROTECT_UI_FORBIDDEN;

    pub fn encrypt(data: &[u8]) -> io::Result<Vec<u8>> {
        convert(data, |input, output| unsafe {
            CryptProtectData(input, None, None, None, None, FLAGS, output)
        })
    }

    pub fn decrypt(data: &[u8]) -> io::Result<Vec<u8>> {
        convert(data, |input, output| unsafe {
            CryptUnprotectData(input, None, None, None, None, FLAGS, output)
        })
    }

    fn convert(
        data: &[u8],
        run: impl FnOnce(&CRYPT_INTEGER_BLOB, &mut CRYPT_INTEGER_BLOB) -> windows_core::Result<()>,
    ) -> io::Result<Vec<u8>> {
        let size = data.len().try_into().map_err(io::Error::other)?;
        let input = CRYPT_INTEGER_BLOB { cbData: size, pbData: data.as_ptr().cast_mut() };
        let mut output = CRYPT_INTEGER_BLOB::default();
        run(&input, &mut output).map_err(io::Error::other)?;
        // Windows made this memory, so it has to be copied and given back.
        unsafe {
            let result = slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(output.pbData.cast())));
            Ok(result)
        }
    }
}

#[cfg(not(windows))]
pub fn encrypt(data: &[u8]) -> std::io::Result<Vec<u8>> {
    Ok(data.to_vec())
}

#[cfg(not(windows))]
pub fn decrypt(data: &[u8]) -> std::io::Result<Vec<u8>> {
    Ok(data.to_vec())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn hides_the_text() {
        let secret = encrypt(b"made-up-123").unwrap();
        assert!(!secret.windows(7).any(|part| part == b"made-up"));
        assert_eq!(decrypt(&secret).unwrap(), b"made-up-123");
        assert!(decrypt(b"not encrypted").is_err());
    }
}
