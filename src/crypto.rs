use crate::model::Certificate;
use anyhow::{Context, Result, bail};
use base64::Engine;
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{Foundation::FILETIME, Security::Cryptography::*},
    core::w,
};

const ENCODING: CERT_QUERY_ENCODING_TYPE = CERT_QUERY_ENCODING_TYPE(0x10001);
fn unix(t: FILETIME) -> i64 {
    ((((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64) / 10_000_000) as i64 - 11644473600
}
unsafe fn name(
    c: *const CERT_CONTEXT,
    kind: u32,
    flags: u32,
    param: Option<*const std::ffi::c_void>,
) -> String {
    unsafe {
        let n = CertGetNameStringW(c, kind, flags, param, None);
        if n == 0 {
            return String::new();
        }
        let mut b = vec![0u16; n as usize];
        CertGetNameStringW(c, kind, flags, param, Some(&mut b));
        String::from_utf16_lossy(&b[..b.len().saturating_sub(1)])
    }
}
unsafe fn oid(c: *const CERT_CONTEXT, id: &[u8]) -> String {
    unsafe { name(c, 3, 0, Some(id.as_ptr().cast())) }
}
unsafe fn from_context(c: *const CERT_CONTEXT) -> Certificate {
    unsafe {
        let i = &*(*c).pCertInfo;
        let mut n = 0;
        let has_key =
            CertGetCertificateContextProperty(c, CERT_KEY_PROV_INFO_PROP_ID, None, &mut n).is_ok();
        let mut hash = [0u8; 20];
        let mut len = 20;
        let _ = CertGetCertificateContextProperty(
            c,
            CERT_SHA1_HASH_PROP_ID,
            Some(hash.as_mut_ptr().cast()),
            &mut len,
        );
        Certificate {
            name: name(c, 4, 0, None),
            org: oid(c, b"2.5.4.10\0"),
            inn: oid(c, b"1.2.643.100.4\0"),
            ogrn: oid(c, b"1.2.643.100.1\0"),
            snils: oid(c, b"1.2.643.100.3\0"),
            personal_inn: oid(c, b"1.2.643.3.131.1.1\0"),
            ogrnip: oid(c, b"1.2.643.100.5\0"),
            serial: hex::encode(
                std::slice::from_raw_parts(i.SerialNumber.pbData, i.SerialNumber.cbData as usize)
                    .iter()
                    .rev()
                    .copied()
                    .collect::<Vec<_>>(),
            )
            .to_uppercase(),
            issuer: name(c, 4, 1, None),
            thumb: hex::encode_upper(hash),
            from: unix(i.NotBefore),
            until: unix(i.NotAfter),
            has_key,
            unavailable: None,
        }
    }
}
pub fn certificates() -> Result<Vec<Certificate>> {
    unsafe {
        let store = CertOpenSystemStoreW(HCRYPTPROV_LEGACY::default(), w!("MY"))?;
        let mut c = std::ptr::null_mut();
        let mut result = vec![];
        loop {
            c = CertEnumCertificatesInStore(store, Some(c));
            if c.is_null() {
                break;
            }
            let mut cert = from_context(c);
            let mut usage = [0u8; 2];
            // An absent key-usage extension permits usage. A present extension must allow signing.
            if CertGetIntendedKeyUsage(ENCODING, c.as_ref().unwrap().pCertInfo, &mut usage).is_ok()
                && usage[0] & 0xc0 == 0
            {
                cert.has_key = false;
                cert.unavailable = Some("Назначение сертификата не разрешает подпись".into());
            }
            if cached_revoked(c) {
                cert.unavailable = Some("Сертификат отозван по доступным данным".into());
            }
            result.push(cert);
        }
        CertCloseStore(store, 0)?;
        result.sort_by_key(|a| std::cmp::Reverse(a.from));
        Ok(result)
    }
}
unsafe fn cached_revoked(c: *const CERT_CONTEXT) -> bool {
    unsafe {
        let para = CERT_CHAIN_PARA {
            cbSize: std::mem::size_of::<CERT_CHAIN_PARA>() as u32,
            ..Default::default()
        };
        let mut chain = std::ptr::null_mut();
        if CertGetCertificateChain(
            HCERTCHAINENGINE::default(),
            c,
            None,
            HCERTSTORE::default(),
            &para,
            CERT_CHAIN_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT
                | CERT_CHAIN_REVOCATION_CHECK_CACHE_ONLY
                | CERT_CHAIN_CACHE_ONLY_URL_RETRIEVAL,
            None,
            &mut chain,
        )
        .is_err()
        {
            return false;
        }
        let revoked = (*chain).TrustStatus.dwErrorStatus & 4 != 0;
        CertFreeCertificateChain(chain);
        revoked
    }
}
pub fn csptest() -> Option<PathBuf> {
    ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|p| PathBuf::from(p).join("Crypto Pro/CSP/csptest.exe"))
        .find(|p| p.is_file())
}
pub struct Verification {
    pub signers: Vec<(Certificate, String)>,
    pub valid: bool,
    pub message: String,
}
fn decoded(bytes: &[u8]) -> Vec<u8> {
    let b = bytes
        .iter()
        .copied()
        .filter(|c| !c.is_ascii_whitespace())
        .collect::<Vec<_>>();
    if bytes.first() == Some(&0x30) {
        bytes.to_vec()
    } else {
        base64::engine::general_purpose::STANDARD
            .decode(b)
            .unwrap_or_else(|_| bytes.to_vec())
    }
}
pub fn verify(data: &[u8], sig: &[u8]) -> Result<Verification> {
    let sig = decoded(sig);
    unsafe {
        let para = CRYPT_VERIFY_MESSAGE_PARA {
            cbSize: std::mem::size_of::<CRYPT_VERIFY_MESSAGE_PARA>() as u32,
            dwMsgAndCertEncodingType: 0x10001,
            ..Default::default()
        };
        let pointers = [data.as_ptr()];
        let lengths = [u32::try_from(data.len())?];
        let mut signers = vec![];
        let mut valid = true;
        for index in 0..64 {
            let mut signer = std::ptr::null_mut();
            let check = CryptVerifyDetachedMessageSignature(
                &para,
                index,
                &sig,
                1,
                pointers.as_ptr(),
                lengths.as_ptr(),
                Some(&mut signer),
            );
            if let Err(e) = check {
                if e.code() == windows::Win32::Foundation::CRYPT_E_NO_SIGNER {
                    break;
                }
                if !signer.is_null() {
                    let _ = CertFreeCertificateContext(Some(signer)).ok();
                }
                if matches!(e.code().0 as u32, 0x80090006 | 0x80091007 | 0xC000A000) {
                    valid = false;
                    break;
                }
                bail!(
                    "Не удалось проверить подпись. Проверьте исходный файл и наличие КриптоПро. Код {}",
                    e.code()
                );
            }
            if signer.is_null() {
                bail!("В подписи не найден сертификат подписанта")
            }
            let cert = from_context(signer);
            let trust = trust(signer);
            CertFreeCertificateContext(Some(signer)).ok()?;
            signers.push((cert, trust));
        }
        if signers.is_empty() && valid {
            bail!("В файле не найдены подписи")
        }
        Ok(Verification {
            signers,
            valid,
            message: if valid {
                "Подпись соответствует файлу".into()
            } else {
                "Подпись не соответствует файлу".into()
            },
        })
    }
}
unsafe fn trust(c: *const CERT_CONTEXT) -> String {
    unsafe {
        let mut chain = std::ptr::null_mut();
        let mut para = CERT_CHAIN_PARA::default();
        para.cbSize = std::mem::size_of_val(&para) as u32;
        if CertGetCertificateChain(
            HCERTCHAINENGINE::default(),
            c,
            None,
            HCERTSTORE::default(),
            &para,
            0x40000000,
            None,
            &mut chain,
        )
        .is_err()
        {
            return "Не удалось построить цепочку доверия".into();
        }
        let status = (*chain).TrustStatus.dwErrorStatus;
        let mut pol = CERT_CHAIN_POLICY_PARA::default();
        pol.cbSize = std::mem::size_of_val(&pol) as u32;
        let mut out = CERT_CHAIN_POLICY_STATUS::default();
        out.cbSize = std::mem::size_of_val(&out) as u32;
        let ok = CertVerifyCertificateChainPolicy(CERT_CHAIN_POLICY_BASE, chain, &pol, &mut out)
            .as_bool();
        CertFreeCertificateChain(chain);
        let mut reasons = vec![];
        if status & 4 != 0 {
            reasons.push("Сертификат отозван")
        }
        if status & 1 != 0 {
            reasons.push("Истёк или ещё не начался срок сертификата в цепочке")
        }
        if status & 0x20 != 0 {
            reasons.push("Издатель не входит в доверенные")
        }
        if status & 0x10000 != 0 {
            reasons.push("Не найдена полная цепочка сертификатов")
        }
        if status & (0x40 | 0x1000000) != 0 {
            reasons.push("Не удалось проверить отзыв сертификата")
        }
        if status == 0 && ok && out.dwError == 0 {
            "Доверие к сертификату подтверждено на момент проверки".into()
        } else if reasons.is_empty() {
            format!("Не удалось подтвердить доверие. Код 0x{:08X}", out.dwError)
        } else {
            reasons.join(". ")
        }
    }
}
pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    let len = std::fs::metadata(path)?.len();
    if len > 128 * 1024 * 1024 {
        bail!("В этой версии максимальный размер файла — 128 МБ")
    }
    let data = std::fs::read(path)?;
    if data.len() > 128 * 1024 * 1024 {
        bail!("Файл слишком большой")
    }
    Ok(data)
}
pub fn sign(
    input: &Path,
    output: &Path,
    expected: &[u8],
    cert: &Certificate,
    overwrite: bool,
) -> Result<Verification> {
    if !cert.eligible() {
        bail!("Сертификат недоступен или срок действия истёк")
    }
    let exe = csptest().context("Не найден КриптоПро CSP. Установите его на этот компьютер.")?;
    let source = std::fs::canonicalize(input)?;
    if output.exists() && std::fs::canonicalize(output)? == source {
        bail!("Исходный файл и подпись совпадают")
    }
    if read_file(input)? != expected {
        bail!("Файл изменился после предпросмотра. Откройте его заново.")
    }
    let parent = output.parent().context("Не определена папка подписи")?;
    let mut snapshot = tempfile::Builder::new()
        .prefix("filesign-input-")
        .tempfile_in(parent)?;
    use std::io::Write;
    snapshot.write_all(expected)?;
    snapshot.as_file().sync_all()?;
    let signature = tempfile::Builder::new()
        .prefix("filesign-signature-")
        .tempfile_in(parent)?;
    let status = std::process::Command::new(exe)
        .creation_flags(0x08000000)
        .args([
            "-sfsign",
            "-sign",
            "-detached",
            "-add",
            "-addsigtime",
            "-cades_strict",
            "-my",
            &cert.thumb,
        ])
        .arg("-in")
        .arg(snapshot.path())
        .arg("-out")
        .arg(signature.path())
        .output()?;
    if !status.status.success() {
        bail!(
            "КриптоПро не создал подпись. Возможно, носитель отключён или ввод PIN отменён. Код {:?}",
            status.status.code()
        )
    }
    let bytes = read_file(signature.path())?;
    let result = verify(expected, &bytes)?;
    if !result.valid {
        bail!("КриптоПро создал подпись, которая не прошла проверку. Предыдущий файл сохранён.")
    }
    if result.signers.len() != 1 || result.signers[0].0.thumb != cert.thumb {
        bail!("Сертификат в подписи отличается от выбранного. Предыдущий файл сохранён.")
    }
    if result
        .signers
        .iter()
        .any(|(_, t)| t.contains("Сертификат отозван"))
    {
        bail!("Сертификат отозван. Подпись не сохранена.")
    }
    if read_file(input)? != expected {
        bail!("Исходный документ изменился во время подписи. Предыдущая подпись сохранена.")
    }
    signature.as_file().sync_all()?;
    if overwrite {
        // Atomic replacement on the same volume. Never delete the previous signature first.
        use std::os::windows::ffi::OsStrExt;
        use windows::{
            Win32::Storage::FileSystem::{
                MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
            },
            core::PCWSTR,
        };
        let src: Vec<u16> = signature
            .path()
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        let dst: Vec<u16> = output.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            MoveFileExW(
                PCWSTR(src.as_ptr()),
                PCWSTR(dst.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )?
        }
    } else {
        signature
            .persist_noclobber(output)
            .map_err(|e| anyhow::anyhow!("Не удалось сохранить подпись. {}", e.error))?;
    }
    Ok(result)
}
