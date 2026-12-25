use super::{App, Certificate, Mchd};
impl App {
    pub(super) fn reason<'a>(&self, index: usize, c: &'a Certificate) -> &'a str {
        if !self.eligible(c) {
            c.unavailable.as_deref().unwrap_or(if !c.has_key {
                "Нет доступа к закрытому ключу"
            } else if c.from > chrono::Utc::now().timestamp() {
                "Срок действия ещё не начался"
            } else {
                "Срок действия истёк"
            })
        } else if let Some(m) = &self.mchd {
            if self.auto && self.selected == Some(index) {
                "Выбран по МЧД"
            } else if m.manual_reason.is_some() {
                "Проверьте реквизиты вручную"
            } else if m.matches(c) {
                "Совпадает с МЧД"
            } else {
                "Реквизиты отличаются от МЧД"
            }
        } else {
            ""
        }
    }

    pub(super) fn explanation(&self) -> String {
        if self.auto
            && let Some(m) = &self.mchd
        {
            let mut reason = if m.ogrnip.is_empty() {
                String::from("Совпали ИНН и ОГРН организации, а также СНИЛС руководителя.")
            } else {
                String::from("Совпали ИНН, ОГРНИП и СНИЛС предпринимателя.")
            };
            if self
                .certs
                .iter()
                .filter(|c| self.eligible(c) && m.matches(c))
                .nth(1)
                .is_some()
            {
                reason.push_str(
                    " Из подходящих сертификатов выбран тот, который начал действовать позже.",
                );
            }
            return reason;
        }
        if self.mismatch() {
            return "Автоматически подтвердить совпадение не удалось. Сверьте данные подписанта с доверенностью.".into();
        }
        if self.mchd.is_some() {
            return "Реквизиты выбранного сертификата соответствуют данным МЧД.".into();
        }
        String::new()
    }

    pub(super) fn example() -> Self {
        let person = Certificate {
            name: "Иванов Алексей Сергеевич".into(),
            org: "ООО «Маяк»".into(),
            inn: "7700000000".into(),
            snils: "00100200345".into(),
            ogrn: "1000000000000".into(),
            from: 1797292800,
            until: 1820966400,
            has_key: true,
            serial: "AF01".into(),
            ..Default::default()
        };
        let earlier = Certificate {
            from: 1772323200,
            until: 1803859200,
            serial: "B207".into(),
            ..person.clone()
        };
        let other = Certificate {
            name: "Петрова Дарья Ильинична".into(),
            org: "ООО «Берег»".into(),
            inn: "7800000000".into(),
            from: 1791763200,
            until: 1823299200,
            serial: "C314".into(),
            unavailable: Some("Другая организация".into()),
            ..Default::default()
        };
        let path = std::path::Path::new(r"Документы\Доверенности\ON_EMCHD_20261224_…a2d4.xml");
        Self {
            demo: true,
            path: Some(path.into()),
            output: Some(path.with_extension("sig")),
            mchd: Some(Mchd {
                issuer: person.org.clone(),
                representatives: vec!["Соколова Анна Олеговна".into()],
                issued: "24.12.2026".into(),
                until: "23.12.2027".into(),
                manual_reason: None,
                inn: person.inn.clone(),
                ogrn: person.ogrn.clone(),
                snils: person.snils.clone(),
                personal_inn: String::new(),
                ogrnip: String::new(),
            }),
            certs: vec![person, earlier, other],
            selected: Some(0),
            auto: true,
            ..Default::default()
        }
    }
}
