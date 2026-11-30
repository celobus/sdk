//! Webhook signatures: [`verify_hmac`] checks the HMAC a sender computed over a request's exact body, in constant
//! time.
//!
//! ```
//! use celobus_sdk::webhook::{HmacAlg, SigEncoding, verify_hmac};
//!
//! let body = b"what do ya want for nothing?";
//! let signature = "sha256=5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";
//! assert!(verify_hmac(HmacAlg::Sha256, b"Jefe", body, signature, SigEncoding::Hex, Some("sha256=")));
//! assert!(!verify_hmac(HmacAlg::Sha256, b"another secret", body, signature, SigEncoding::Hex, Some("sha256=")));
//! ```

use base64::Engine as _;
use hmac::{Hmac, Mac};

/// The hash of an HMAC signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HmacAlg {
    Sha1,
    Sha256,
    Sha512,
}

/// How a signature is written: hexadecimal (any case) or base64 (the standard alphabet, with or without padding).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SigEncoding {
    Hex,
    Base64,
}

/// Whether `signature` is the HMAC of `body` with `secret`, compared in constant time.
///
/// `body` is the request's body as it came ([`crate::HttpRequest::body`]), never a re-encoded copy. `prefix`, such as
/// `sha256=` or `v1=`, is stripped before decoding; a signature without it is false. Whitespace around the signature
/// is ignored. A signature that does not decode, or decodes to the wrong length, is false.
pub fn verify_hmac(
    alg: HmacAlg,
    secret: &[u8],
    body: &[u8],
    signature: &str,
    encoding: SigEncoding,
    prefix: Option<&str>,
) -> bool {
    let mut signature = signature.trim();
    if let Some(prefix) = prefix {
        match signature.strip_prefix(prefix) {
            Some(rest) => signature = rest,
            None => return false,
        }
    }
    let Some(expected) = decode(signature, encoding) else {
        return false;
    };
    match alg {
        HmacAlg::Sha1 => verify::<Hmac<sha1::Sha1>>(secret, body, &expected),
        HmacAlg::Sha256 => verify::<Hmac<sha2::Sha256>>(secret, body, &expected),
        HmacAlg::Sha512 => verify::<Hmac<sha2::Sha512>>(secret, body, &expected),
    }
}

fn verify<M: Mac + hmac::digest::KeyInit>(secret: &[u8], body: &[u8], expected: &[u8]) -> bool {
    let Ok(mut mac) = <M as hmac::digest::KeyInit>::new_from_slice(secret) else {
        return false;
    };
    mac.update(body);
    // constant time, and false for a wrong length
    mac.verify_slice(expected).is_ok()
}

fn decode(signature: &str, encoding: SigEncoding) -> Option<Vec<u8>> {
    if signature.is_empty() {
        return None;
    }
    match encoding {
        SigEncoding::Hex => hex::decode(signature).ok(),
        SigEncoding::Base64 => {
            let engine = base64::engine::GeneralPurpose::new(
                &base64::alphabet::STANDARD,
                base64::engine::GeneralPurposeConfig::new()
                    .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
            );
            engine.decode(signature).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    // RFC 4231, test case 2: key "Jefe", data "what do ya want for nothing?"
    const DATA: &[u8] = b"what do ya want for nothing?";
    const SHA256: &str = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";
    const SHA512: &str = "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea250554\
                          9758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737";
    // RFC 2202, test case 2
    const SHA1: &str = "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79";

    #[test]
    fn rfc_vectors() {
        assert!(verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            SHA256,
            SigEncoding::Hex,
            None
        ));
        assert!(verify_hmac(
            HmacAlg::Sha512,
            b"Jefe",
            DATA,
            SHA512,
            SigEncoding::Hex,
            None
        ));
        assert!(verify_hmac(
            HmacAlg::Sha1,
            b"Jefe",
            DATA,
            SHA1,
            SigEncoding::Hex,
            None
        ));
        // RFC 4231, test case 1: a 20-byte key of 0x0b, "Hi There"
        assert!(verify_hmac(
            HmacAlg::Sha256,
            &[0x0b; 20],
            b"Hi There",
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
            SigEncoding::Hex,
            None
        ));
        // the wrong algorithm, secret or body
        assert!(!verify_hmac(
            HmacAlg::Sha512,
            b"Jefe",
            DATA,
            SHA256,
            SigEncoding::Hex,
            None
        ));
        assert!(!verify_hmac(
            HmacAlg::Sha256,
            b"jefe",
            DATA,
            SHA256,
            SigEncoding::Hex,
            None
        ));
        assert!(!verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            b"what do ya want",
            SHA256,
            SigEncoding::Hex,
            None
        ));
    }

    #[test]
    fn encodings_and_prefixes() {
        let raw = hex::decode(SHA256).unwrap();
        let upper = SHA256.to_ascii_uppercase();
        assert!(verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            &upper,
            SigEncoding::Hex,
            None
        ));
        let padded = b64(&raw);
        assert!(padded.ends_with('='));
        assert!(verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            &padded,
            SigEncoding::Base64,
            None
        ));
        let unpadded = padded.trim_end_matches('=');
        assert!(verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            unpadded,
            SigEncoding::Base64,
            None
        ));
        // the base64 text is not hex, and the hex text is not this base64
        assert!(!verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            &padded,
            SigEncoding::Hex,
            None
        ));
        assert!(!verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            SHA256,
            SigEncoding::Base64,
            None
        ));

        let prefixed = format!("sha256={SHA256}");
        assert!(verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            &prefixed,
            SigEncoding::Hex,
            Some("sha256=")
        ));
        assert!(verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            &format!("  {prefixed}\n"),
            SigEncoding::Hex,
            Some("sha256=")
        ));
        // the prefix is required when named, and not stripped when not named
        assert!(!verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            SHA256,
            SigEncoding::Hex,
            Some("sha256=")
        ));
        assert!(!verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            &prefixed,
            SigEncoding::Hex,
            None
        ));
        let b64_prefixed = format!("v1={padded}");
        assert!(verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            &b64_prefixed,
            SigEncoding::Base64,
            Some("v1=")
        ));
    }

    /// The edge cases every SDK's helper answers the same (key "Jefe", the RFC 4231 data); the TypeScript and C#
    /// tests hold the same list.
    #[test]
    fn shared_edge_cases() {
        const S256: &str = "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM=";
        const S512: &str = "Fkt6e/z4GeLjlfvnO1bgo4e9ZCIugx/WECcM1+olBVSXWL91wFqZSm0DT2X48Ob9yuqxo01Ka0tjbgcKOLznNw==";
        use HmacAlg::{Sha256 as A256, Sha512 as A512};
        use SigEncoding::{Base64 as B64, Hex};
        let cases: &[(HmacAlg, &str, SigEncoding, Option<&str>, bool)] = &[
            (A256, S256, B64, None, true),
            (
                A256,
                "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM",
                B64,
                None,
                true,
            ),
            (
                A256,
                "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM==",
                B64,
                None,
                false,
            ),
            (A512, S512, B64, None, true),
            (A512, &S512[..S512.len() - 1], B64, None, true),
            (A512, &S512[..S512.len() - 2], B64, None, true),
            (A512, &format!("{S512}="), B64, None, false),
            (
                A256,
                "W9zBRr9gdU5qBCQm CJV1x1oAPwidJzmDnexYuWTsOEM=",
                B64,
                None,
                false,
            ),
            (
                A512,
                &S512.replace('/', "_").replace('+', "-"),
                B64,
                None,
                false,
            ),
            (A256, &format!(" \t{S256}\r\n"), B64, None, true),
            (A256, &format!("v1={S256}"), B64, Some("v1="), true),
            (A256, SHA256, Hex, None, true),
            (A256, &SHA256.to_ascii_uppercase(), Hex, None, true),
            (A256, &format!("  {SHA256}  "), Hex, None, true),
            (
                A256,
                &format!("{} {}", &SHA256[..32], &SHA256[32..]),
                Hex,
                None,
                false,
            ),
            (A256, &SHA256[1..], Hex, None, false),
            (A256, SHA256, Hex, Some(""), true),
            (
                A256,
                &format!("sha256={SHA256}"),
                Hex,
                Some("sha256="),
                true,
            ),
            (
                A256,
                &format!(" sha256={SHA256} "),
                Hex,
                Some("sha256="),
                true,
            ),
            (
                A256,
                &format!("sha256= {SHA256}"),
                Hex,
                Some("sha256="),
                false,
            ),
            (
                A256,
                &format!("SHA256={SHA256}"),
                Hex,
                Some("sha256="),
                false,
            ),
            (A256, SHA256, Hex, Some("sha256="), false),
            (A256, "sha256=", Hex, Some("sha256="), false),
            (A256, "", B64, None, false),
            (A256, "=", B64, None, false),
            // the last symbol's unused bits set: not the canonical encoding
            (
                A256,
                "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEN=",
                B64,
                None,
                false,
            ),
        ];
        for (i, (alg, sig, enc, prefix, want)) in cases.iter().enumerate() {
            assert_eq!(
                verify_hmac(*alg, b"Jefe", DATA, sig, *enc, *prefix),
                *want,
                "case {i}: {sig:?}"
            );
        }
    }

    #[test]
    fn malformed_signatures() {
        for sig in ["", "zz", "5bdcc1", &SHA256[..63], &format!("{SHA256}00")] {
            assert!(
                !verify_hmac(HmacAlg::Sha256, b"Jefe", DATA, sig, SigEncoding::Hex, None),
                "{sig}"
            );
        }
        assert!(!verify_hmac(
            HmacAlg::Sha256,
            b"Jefe",
            DATA,
            "!!!",
            SigEncoding::Base64,
            None
        ));
        // an empty secret is a valid HMAC key
        assert!(!verify_hmac(
            HmacAlg::Sha256,
            b"",
            DATA,
            SHA256,
            SigEncoding::Hex,
            None
        ));
    }
}
