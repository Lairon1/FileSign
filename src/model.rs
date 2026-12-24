use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct Certificate {
    pub name: String,
    pub org: String,
    pub inn: String,
    pub ogrn: String,
    pub snils: String,
    pub personal_inn: String,
    pub ogrnip: String,
    pub serial: String,
    pub thumb: String,
    pub issuer: String,
    pub from: i64,
    pub until: i64,
    pub has_key: bool,
    pub unavailable: Option<String>,
}
impl Certificate {
    pub fn eligible(&self) -> bool {
        let now = chrono::Utc::now().timestamp();
        self.has_key && self.unavailable.is_none() && self.from <= now && now <= self.until
    }
    pub fn period(&self) -> String {
        format!("{} — {}", date(self.from), date(self.until))
    }
    pub fn matches_query(&self, query: &str) -> bool {
        let text = normalize(&format!(
            "{} {} {} {} {} {} {}",
            self.name, self.org, self.inn, self.personal_inn, self.serial, self.issuer, self.ogrnip
        ));
        normalize(query)
            .split_whitespace()
            .all(|w| text.contains(w))
    }
}
pub fn date(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0)
        .map(|d| d.format("%d.%m.%Y").to_string())
        .unwrap_or_default()
}
fn normalize(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}
fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

#[derive(Clone, Debug)]
pub struct Mchd {
    pub issuer: String,
    pub representatives: Vec<String>,
    pub issued: String,
    pub until: String,
    pub inn: String,
    pub ogrn: String,
    pub snils: String,
    pub personal_inn: String,
    pub ogrnip: String,
    pub manual_reason: Option<String>,
}
fn names(n: roxmltree::Node<'_, '_>) -> String {
    if let Some(org) = n.descendants().find_map(|x| x.attribute("НаимОрг")) {
        return org.to_string();
    }
    n.descendants()
        .find(|x| x.has_tag_name("ФИО"))
        .map(|x| {
            ["Фамилия", "Имя", "Отчество"]
                .iter()
                .filter_map(|a| x.attribute(*a))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_else(|| "Сведения не указаны".into())
}
fn attr(n: roxmltree::Node<'_, '_>, key: &str) -> String {
    n.descendants()
        .find_map(|x| x.attribute(key))
        .unwrap_or_default()
        .into()
}
pub fn parse_mchd(bytes: &[u8]) -> Result<Option<Mchd>> {
    if bytes.len() > 16 * 1024 * 1024 {
        bail!("XML больше 16 МБ. Предпросмотр МЧД недоступен.")
    }
    let text =
        std::str::from_utf8(bytes).context("XML должен быть в UTF-8 для распознавания МЧД")?;
    let doc = roxmltree::Document::parse_with_options(
        text.trim_start_matches('\u{feff}'),
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: 100_000,
        },
    )?;
    let root = doc.root_element();
    if !root.has_tag_name("Доверенность") {
        return Ok(None);
    }
    if root.attribute("ВерсФорм") != Some("EMCHD_1") {
        bail!("Версия МЧД не поддерживается. Доступно обычное подписание.")
    }
    let issuers: Vec<_> = root
        .descendants()
        .filter(|n| {
            n.has_tag_name("СвДоверит") && !n.ancestors().any(|a| a.has_tag_name("Передов"))
        })
        .collect();
    let n = *issuers
        .first()
        .context("Не найдены сведения о доверителе")?;
    let info = root
        .descendants()
        .find(|x| x.attribute("ДатаВыдДовер").is_some())
        .unwrap_or(root);
    let reps = root
        .descendants()
        .filter(|n| n.has_tag_name("СвУпПред"))
        .map(names)
        .collect();
    let mut reason = None;
    if issuers.len() != 1 {
        reason = Some("Несколько доверителей. Выберите сертификат вручную.".into())
    }
    if root.descendants().any(|n| n.has_tag_name("Передов")) {
        reason = Some("Передоверие. Нужно выбрать сертификат лица, передающего полномочия.".into())
    }
    let leaders: Vec<_> = n
        .descendants()
        .filter(|x| x.has_tag_name("ЛицоБезДов"))
        .collect();
    if leaders.len() > 1
        || n.descendants().any(|x| {
            x.attribute("ПолнЮЛ") == Some("2")
                || x.attribute("ЕИОУК") == Some("1")
                || x.attribute("ЕИОИП") == Some("1")
        })
    {
        reason = Some("Сложная структура полномочий. Выберите подписанта вручную.".into());
    }
    let leader = leaders.first().copied().unwrap_or(n);
    let ogrnip = attr(n, "ОГРНИП");
    let snils = attr(leader, "СНИЛС");
    let personal = attr(leader, "ИННФЛ");
    let inn = if ogrnip.is_empty() {
        attr(n, "ИННЮЛ")
    } else {
        attr(n, "ИННФЛ")
    };
    let ogrn = attr(n, "ОГРН");
    if inn.is_empty() || snils.is_empty() || (ogrn.is_empty() && ogrnip.is_empty()) {
        reason = Some(
            "Недостаточно идентификаторов для точного подбора. Выберите сертификат вручную.".into(),
        );
    }
    let issuer = issuers
        .iter()
        .map(|x| names(*x))
        .collect::<Vec<_>>()
        .join(" · ");
    Ok(Some(Mchd {
        issuer,
        representatives: reps,
        issued: attr(info, "ДатаВыдДовер"),
        until: attr(info, "СрокДейст"),
        inn,
        ogrn,
        snils,
        personal_inn: personal,
        ogrnip,
        manual_reason: reason,
    }))
}
impl Mchd {
    pub fn matches(&self, c: &Certificate) -> bool {
        if self.manual_reason.is_some() {
            return false;
        }
        let correct = if self.ogrnip.is_empty() {
            self.inn == c.inn && self.ogrn == c.ogrn
        } else {
            self.inn == c.personal_inn && self.ogrnip == c.ogrnip
        };
        correct
            && digits(&self.snils) == digits(&c.snils)
            && (self.personal_inn.is_empty() || self.personal_inn == c.personal_inn)
    }
}
pub fn auto_select(m: &Mchd, cs: &[Certificate]) -> Option<usize> {
    let mut candidates: Vec<_> = cs
        .iter()
        .enumerate()
        .filter(|(_, c)| c.eligible() && m.matches(c))
        .collect();
    candidates.sort_by_key(|(_, c)| std::cmp::Reverse(c.from));
    if candidates.len() > 1 && candidates[0].1.from == candidates[1].1.from {
        None
    } else {
        candidates.first().map(|(i, _)| *i)
    }
}
pub fn signature_path(p: &Path) -> Result<PathBuf> {
    if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sig")) {
        bail!("Выбран файл подписи. Используйте «Проверить подпись».")
    }
    Ok(p.with_extension("sig"))
}
pub fn originals(sig: &Path) -> Vec<PathBuf> {
    let Some(parent) = sig.parent() else {
        return vec![];
    };
    let Ok(items) = std::fs::read_dir(parent) else {
        return vec![];
    };
    items
        .filter_map(|x| x.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p != sig && p.file_stem() == sig.file_stem())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn xml(extra: &str) -> Vec<u8> {
        format!(r#"<Доверенность ВерсФорм="EMCHD_1"><Документ><Довер><СвДов ДатаВыдДовер="24.12.2026" СрокДейст="24.12.2027"/><СвДоверит><Доверит><РосОргДовер><СвРосОрг НаимОрг="Маяк" ИННЮЛ="7700000000" ОГРН="1000000000000"/><ЛицоБезДов><СвФЛ СНИЛС="001-002-003 45" ИННФЛ="000000000001"><ФИО Фамилия="Иванов" Имя="Иван"/></СвФЛ></ЛицоБезДов></РосОргДовер></Доверит></СвДоверит><СвУпПред><ФИО Фамилия="Другой" Имя="Человек"/></СвУпПред>{extra}</Довер></Документ></Доверенность>"#).into_bytes()
    }
    fn cert() -> Certificate {
        Certificate {
            name: "Иванов".into(),
            org: "Маяк".into(),
            inn: "7700000000".into(),
            ogrn: "1000000000000".into(),
            snils: "00100200345".into(),
            personal_inn: "000000000001".into(),
            from: 1,
            until: i64::MAX,
            has_key: true,
            ..Default::default()
        }
    }
    #[test]
    fn match_and_newest() {
        let m = parse_mchd(&xml("")).unwrap().unwrap();
        let a = cert();
        let mut b = cert();
        b.from = 2;
        assert_eq!(auto_select(&m, &[a, b]), Some(1));
        assert_eq!(m.representatives, vec!["Другой Человек"])
    }
    #[test]
    fn ambiguity_and_wrong_org() {
        let m = parse_mchd(&xml("")).unwrap().unwrap();
        assert_eq!(auto_select(&m, &[cert(), cert()]), None);
        let mut c = cert();
        c.inn = "7800000000".into();
        assert!(!m.matches(&c))
    }
    #[test]
    fn no_delegate_auto() {
        let m = parse_mchd(&xml("<Передов/>")).unwrap().unwrap();
        assert!(auto_select(&m, &[cert()]).is_none())
    }
    #[test]
    fn reject_dtd() {
        assert!(parse_mchd(br#"<!DOCTYPE x [<!ENTITY x "x">]><x/>"#).is_err())
    }
    #[test]
    fn query() {
        let c = cert();
        assert!(c.matches_query("МАЯК ива"));
        assert!(!c.matches_query("Маяк Петров"))
    }
    #[test]
    fn prevent_signing_signature() {
        assert!(signature_path(Path::new("x.SIG")).is_err());
        assert_eq!(
            signature_path(Path::new("x.xml")).unwrap(),
            Path::new("x.sig")
        )
    }

    #[test]
    fn future_and_expired_certificates_are_excluded() {
        let m = parse_mchd(&xml("")).unwrap().unwrap();
        let good = cert();
        let mut future = cert();
        future.from = chrono::Utc::now().timestamp() + 3600;
        let mut expired = cert();
        expired.until = chrono::Utc::now().timestamp() - 1;
        let mut no_key = cert();
        no_key.has_key = false;
        assert_eq!(auto_select(&m, &[good, future, expired, no_key]), Some(0));
    }

    #[test]
    fn ip_identity_does_not_match_personal_certificate() {
        let mut m = parse_mchd(&xml("")).unwrap().unwrap();
        m.ogrnip = "300000000000001".into();
        m.inn = "000000000001".into();
        let mut personal = cert();
        personal.inn.clear();
        personal.ogrn.clear();
        assert!(!m.matches(&personal));
        personal.ogrnip = m.ogrnip.clone();
        assert!(m.matches(&personal));
    }
}
