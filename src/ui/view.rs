use super::{App, Certificate, Mchd, Screen, model};
use serde_json::{Value, json};
use std::path::Path;

fn file(p: &Path) -> Value {
    json!({
        "name": p.file_name().unwrap_or_default().to_string_lossy(),
        "folder": p.parent().unwrap_or_else(|| Path::new("")).to_string_lossy(),
        "path": p.to_string_lossy(),
    })
}

fn identity(c: &Certificate) -> Value {
    json!({
        "name": c.name, "org": c.org,
        "inn": if c.inn.is_empty() { &c.personal_inn } else { &c.inn },
        "period": c.period().replace('—', "–"), "until": model::date(c.until), "serial": c.serial,
    })
}

impl App {
    fn certificate(&self, index: usize, c: &Certificate) -> Value {
        let mut item = identity(c);
        let reason = if !self.eligible(c) {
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
        };
        item["reason"] = json!(reason);
        item["eligible"] = json!(self.eligible(c));
        item
    }

    fn explanation(&self) -> String {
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

    pub(super) fn filter(&self, query: &str) -> Value {
        let matches: Vec<_> = self
            .certs
            .iter()
            .enumerate()
            .filter(|(_, c)| c.matches_query(query))
            .map(|(i, _)| i)
            .collect();
        json!({"revision": self.revision, "query": query, "matches": matches})
    }

    pub(super) fn state(&self) -> Value {
        let screen = match self.screen {
            Screen::Picker => "picker",
            Screen::Confirm { .. } => "confirm",
            Screen::Result => "result",
            Screen::Form if self.path.is_none() => "empty",
            Screen::Form if self.verify_mode() => "verify",
            Screen::Form => "sign",
        };
        let mut state = json!({
            "revision": self.revision, "screen": screen, "demo": self.demo,
            "busy": self.busy, "error": self.error, "notice": self.notice,
            "loading": self.loading, "ready": self.ready(), "auto": self.auto,
            "selected": self.selected, "mismatch": self.mismatch(),
            "replace": matches!(self.screen, Screen::Confirm { replace: true }),
            "document": self.path.as_deref().map(file),
            "output": self.output.as_deref().map(file),
            "original": self.original.as_deref().map(file),
            "mchd": self.mchd.as_ref().map(|m| json!({
                "issuer": m.issuer, "representatives": m.representatives,
                "issued": m.issued, "until": m.until, "manual": m.manual_reason,
            })),
            "certificate": self.selected.and_then(|i| self.certs.get(i).map(|c| self.certificate(i,c))),
            "explanation": self.explanation(),
        });
        if self.screen == Screen::Picker {
            state["certs"] = Value::Array(
                self.certs
                    .iter()
                    .enumerate()
                    .map(|(i, c)| self.certificate(i, c))
                    .collect(),
            );
        }
        if let Some(r) = &self.report {
            state["report"] = json!({
                "message": r.message, "valid": r.valid,
                "saved": self.success.as_deref().map(file),
                "signers": r.signers.iter().map(|(c,trust)| json!({"cert":identity(c),"trust":trust})).collect::<Vec<_>>(),
            });
        }
        state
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
        let path = Path::new(r"Документы\Доверенности\ON_EMCHD_20261224_…a2d4.xml");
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
