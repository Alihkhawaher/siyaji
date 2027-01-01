//! May this app have this fact? The user chooses the region whose rules count, and gives consent per app: for one fact or a whole group.
//! Consent is off until the user switches it on. rules.json: "region": "Saudi Arabia", and per app "consent": {"id": true, "bios": false}.
use super::Points;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Answer {
    Allowed,   // fine without asking, or the user said yes
    Told,      // allowed, and the user is told
    NoConsent, // refused: the region's rules want consent, and there is none
    Never,     // refused: hard to justify even with a reason; only the user's own yes opens it
    SaidNo,    // refused: the user switched it off
}

impl Answer {
    /// As the service says it on the pipe.
    pub fn word(self) -> &'static str {
        match self {
            Answer::Allowed => "allowed",
            Answer::Told => "told",
            Answer::NoConsent => "no-consent",
            Answer::Never => "not-acceptable",
            Answer::SaidNo => "said-no",
        }
    }

    pub fn refused(self) -> bool {
        !matches!(self, Answer::Allowed | Answer::Told)
    }
}

const ORDER: [&str; 4] = ["ok", "tell", "ask", "no"];

impl Points {
    /// The region's rating of a fact's group. A region that isn't known: the strictest of all, never the mildest.
    fn rating(&self, region: &str, group: usize) -> usize {
        let of = |l: &(String, Vec<String>)| ORDER.iter().position(|o| *o == l.1[group]).unwrap_or(3);
        match self.law.iter().find(|l| l.0.eq_ignore_ascii_case(region)) {
            Some(l) => of(l),
            None => self.law.iter().map(of).max().unwrap_or(3),
        }
    }

    pub fn answer(&self, region: &str, consent: &Value, i: usize) -> Answer {
        let p = &self.list[i];
        // one fact counts more than its group; anything but true or false is no consent
        // what Windows' own parts ask for in every app is refused only by its own name: without it an app can fail (measured with Edge)
        let group = consent[&p.group].as_bool().filter(|yes| *yes || !p.common);
        match consent[&p.id].as_bool().or(group) {
            Some(true) => return Answer::Allowed,
            Some(false) => return Answer::SaidNo,
            None => {}
        }
        if p.common {
            return Answer::Allowed; // Windows' own libraries ask for it in every app
        }
        match self.groups.iter().position(|g| g.0 == p.group).map_or(3, |g| self.rating(region, g)) {
            0 => Answer::Allowed,
            1 => Answer::Told,
            2 => Answer::NoConsent,
            _ => Answer::Never,
        }
    }

    /// Whose rules count where Windows is set to this country ("SA")? Until the user chooses. "" for a country that isn't in the list.
    pub fn region_of(&self, country: &str) -> &str {
        self.countries.iter().find(|c| c.1.split(' ').any(|x| x.eq_ignore_ascii_case(country))).map_or("", |c| c.0.as_str())
    }

    /// The region's word for a group: ok, tell, ask, no.
    pub fn word(&self, region: &str, group: &str) -> &'static str {
        ORDER[self.groups.iter().position(|g| g.0 == group).map_or(3, |g| self.rating(region, g))]
    }

    pub fn regions(&self) -> Vec<&str> {
        self.law.iter().map(|l| l.0.as_str()).collect()
    }

    /// What would happen to each fact the app has asked for so far.
    pub fn plan(&self, seen: &Value, region: &str, consent: &Value) -> String {
        let known = self.regions().iter().any(|r| r.eq_ignore_ascii_case(region));
        let mut out = format!("Rules of: {}\n", if known { region } else { "the strictest of all regions, because this one is not in the list" });
        for (i, p) in self.list.iter().enumerate().filter(|(_, p)| !seen[&p.id].is_null()) {
            let why = match self.answer(region, consent, i) {
                Answer::Allowed => "allowed",
                Answer::Told => "allowed, you are told",
                Answer::NoConsent => "REFUSED, no consent",
                Answer::Never => "REFUSED, not acceptable",
                Answer::SaidNo => "REFUSED, you switched it off",
            };
            out += &format!("  {why:<29} {}\n", p.name);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(p: &Points, id: &str) -> usize {
        p.list.iter().position(|x| x.id == id).unwrap()
    }

    #[test]
    fn without_consent_the_region_decides() {
        let (p, none) = (Points::new(), json!({}));
        for (region, id, want) in [
            ("Saudi Arabia", "machine-guid", Answer::Told), ("EU", "machine-guid", Answer::NoConsent), ("UAE", "machine-guid", Answer::NoConsent), ("UK", "antivirus", Answer::Told),
            ("Saudi Arabia", "hosts-file", Answer::NoConsent), ("California", "hosts-file", Answer::Told), ("California", "installed-programs", Answer::NoConsent), ("EU", "installed-programs", Answer::Never),
            ("Saudi Arabia", "documents", Answer::Never), ("EU", "time-zone", Answer::Allowed), ("China", "time-zone", Answer::Told), ("EU", "graphics", Answer::Allowed),
        ] {
            assert_eq!(p.answer(region, &none, at(&p, id)), want, "{region} {id}");
        }
    }

    #[test]
    fn nothing_personal_is_open_anywhere_without_a_yes() {
        let p = Points::new();
        for region in p.regions().into_iter().chain(["", "Atlantis"]) {
            for (i, x) in p.list.iter().enumerate().filter(|(_, x)| x.group == "personal") {
                assert!(p.answer(region, &Value::Null, i).refused(), "{region} {}", x.id);
            }
        }
    }

    #[test]
    fn an_unknown_region_gets_the_strictest_rules() {
        let p = Points::new();
        for i in 0..p.list.len() {
            let strict = p.answer("Atlantis", &Value::Null, i);
            assert!(p.regions().iter().all(|r| strict.refused() || !p.answer(r, &Value::Null, i).refused()), "{}", p.list[i].id);
        }
        assert_eq!(p.answer("saudi arabia", &Value::Null, at(&p, "bios")), Answer::Told); // small letters are the same region
    }

    #[test]
    fn a_country_has_its_region() {
        let p = Points::new();
        for (c, want) in [("SA", "Saudi Arabia"), ("de", "EU"), ("GB", "UK"), ("US", "California"), ("JP", ""), ("", "")] {
            assert_eq!(p.region_of(c), want, "{c}");
        }
        assert!(p.regions().iter().all(|r| p.countries.iter().any(|c| c.0 == *r)));
        assert_eq!((p.word("EU", "id"), p.word("Saudi Arabia", "id"), p.word("Atlantis", "programs")), ("ask", "tell", "no"));
    }

    #[test]
    fn the_users_word_counts_most() {
        let p = Points::new();
        let c = json!({"id": true, "bios": false, "documents": true, "graphics": false, "antivirus": "yes"});
        assert_eq!(p.answer("EU", &c, at(&p, "machine-guid")), Answer::Allowed); // the group's yes
        assert_eq!(p.answer("EU", &c, at(&p, "bios")), Answer::SaidNo); // but not for this one
        assert_eq!(p.answer("EU", &c, at(&p, "documents")), Answer::Allowed);
        assert_eq!(p.answer("EU", &c, at(&p, "keys")), Answer::Never); // a yes for documents is none for keys
        assert_eq!(p.answer("Saudi Arabia", &c, at(&p, "graphics")), Answer::SaidNo);
        let all = json!({"account": false, "network": false, "basic": false});
        assert_eq!((p.answer("EU", &all, at(&p, "pc-name")), p.answer("EU", &all, at(&p, "company")), p.answer("EU", &all, at(&p, "time-zone"))), (Answer::Allowed, Answer::SaidNo, Answer::SaidNo));
        assert_eq!(p.answer("EU", &c, at(&p, "antivirus")), Answer::NoConsent); // not true: no consent
    }
}
