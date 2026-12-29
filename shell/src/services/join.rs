use crate::secret::Secret;
use std::collections::HashMap;
use zbus::Variant;
use zestshell_common::files;
use zestshell_common::tr;

const LONGEST_NAME: usize = 32;
const NOT_REQUIRED: u32 = 4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Security {
    Open,
    #[default]
    Personal,
    Enterprise,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    Peap,
    Ttls,
    Tls,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Inner {
    #[default]
    Mschapv2,
    Pap,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Trust {
    #[default]
    System,
    File,
    Anyone,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Join {
    pub name: String,
    pub is_hidden: bool,
    pub security: Security,
    pub method: Method,
    pub inner: Inner,
    pub trust: Trust,
    pub user: String,
    pub password: Secret,
    pub anonymous: String,
    pub domain: String,
    pub authority: String,
    pub certificate: String,
    pub key: String,
}

pub type Group<'a> = HashMap<&'static str, Variant<'a>>;
pub type Settings<'a> = HashMap<&'static str, Group<'a>>;

fn place(path: &str) -> Variant<'static> {
    let mut place = format!("file://{}", files::expand(path.trim()).display()).into_bytes();
    place.push(0);
    place.into()
}

fn is_file(path: &str) -> bool {
    !path.trim().is_empty() && files::expand(path.trim()).is_file()
}

pub fn personal(password: &str, only_sae: bool) -> Group<'_> {
    let kind = if only_sae { "sae" } else { "wpa-psk" };
    Group::from([("key-mgmt", kind.into()), ("psk", password.into())])
}

impl Join {
    pub fn key_file(&self) -> &str {
        if self.key.trim().is_empty() {
            &self.certificate
        } else {
            &self.key
        }
    }

    pub fn missing(&self) -> Option<&'static str> {
        let password = self.password.text();
        let is_key = password.len() == 64 && password.bytes().all(|byte| byte.is_ascii_hexdigit());
        let is_tls = self.method == Method::Tls;
        if self.name.is_empty() {
            return Some(tr!("Enter the name of the network"));
        }
        if self.name.len() > LONGEST_NAME {
            return Some(tr!("The name is too long. It has up to 32 bytes"));
        }
        match self.security {
            Security::Open => None,
            Security::Personal if (8..=63).contains(&password.len()) || is_key => None,
            Security::Personal => Some(tr!("The password has 8 to 63 characters")),
            Security::Enterprise if self.user.trim().is_empty() => Some(tr!("Enter the user")),
            Security::Enterprise if password.is_empty() && !is_tls => {
                Some(tr!("Enter the password"))
            }
            Security::Enterprise if is_tls && !is_file(&self.certificate) => {
                Some(tr!("The file of the client certificate was not found"))
            }
            Security::Enterprise if is_tls && !is_file(self.key_file()) => {
                Some(tr!("The file of the private key was not found"))
            }
            Security::Enterprise if self.trust == Trust::File && !is_file(&self.authority) => {
                Some(tr!("The file of the certificate authority was not found"))
            }
            Security::Enterprise => None,
        }
    }

    fn login(&self) -> Group<'_> {
        let method = match self.method {
            Method::Peap => "peap",
            Method::Ttls => "ttls",
            Method::Tls => "tls",
        };
        let mut login = Group::from([
            ("eap", vec![method].into()),
            ("identity", self.user.trim().into()),
        ]);
        let password = self.password.text();
        if self.method == Method::Tls {
            login.insert("client-cert", place(&self.certificate));
            login.insert("private-key", place(self.key_file()));
            if password.is_empty() {
                login.insert("private-key-password-flags", NOT_REQUIRED.into());
            } else {
                login.insert("private-key-password", password.into());
            }
        } else {
            let inner = match self.inner {
                Inner::Pap if self.method == Method::Ttls => "pap",
                _ => "mschapv2",
            };
            login.insert("phase2-auth", inner.into());
            login.insert("password", password.into());
            if !self.anonymous.trim().is_empty() {
                login.insert("anonymous-identity", self.anonymous.trim().into());
            }
        }
        match self.trust {
            Trust::System => {
                login.insert("system-ca-certs", true.into());
            }
            Trust::File => {
                login.insert("ca-cert", place(&self.authority));
            }
            Trust::Anyone => {}
        }
        if self.trust != Trust::Anyone && !self.domain.trim().is_empty() {
            login.insert("domain-suffix-match", self.domain.trim().into());
        }
        login
    }

    pub fn settings(&self) -> Settings<'_> {
        let mut settings = Settings::new();
        if self.is_hidden {
            let wireless = Group::from([
                ("ssid", self.name.as_bytes().to_vec().into()),
                ("mode", "infrastructure".into()),
                ("hidden", true.into()),
            ]);
            let connection = Group::from([
                ("id", self.name.as_str().into()),
                ("type", "802-11-wireless".into()),
            ]);
            settings.insert("connection", connection);
            settings.insert("802-11-wireless", wireless);
        }
        match self.security {
            Security::Open => {}
            Security::Personal => {
                let security = personal(self.password.text(), false);
                settings.insert("802-11-wireless-security", security);
            }
            Security::Enterprise => {
                let security = Group::from([("key-mgmt", "wpa-eap".into())]);
                settings.insert("802-11-wireless-security", security);
                settings.insert("802-1x", self.login());
            }
        }
        settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(text: &str) -> Secret {
        let mut secret = Secret::default();
        secret.add(text);
        secret
    }

    fn text<'a>(settings: &'a Settings<'_>, group: &str, key: &str) -> &'a str {
        settings[group][key].downcast_ref().unwrap()
    }

    fn bytes(settings: &Settings<'_>, group: &str, key: &str) -> Vec<u8> {
        settings[group][key]
            .try_clone()
            .unwrap()
            .try_into()
            .unwrap()
    }

    fn login() -> Join {
        Join {
            name: "eduroam".into(),
            security: Security::Enterprise,
            user: "ann@example.org ".into(),
            password: secret("orange"),
            ..Join::default()
        }
    }

    #[test]
    fn a_hidden_network_is_described_completely() {
        let mut join = Join {
            name: "Cellar é".into(),
            is_hidden: true,
            password: secret("short"),
            ..Join::default()
        };
        assert_eq!(join.missing(), Some("The password has 8 to 63 characters"));
        join.password = secret(&"é".repeat(32));
        assert!(join.missing().is_some());
        join.password = secret(&"0f".repeat(32));
        assert_eq!(join.missing(), None);
        join.password = secret("long enough");
        assert_eq!(join.missing(), None);
        let settings = join.settings();
        assert_eq!(text(&settings, "connection", "type"), "802-11-wireless");
        assert_eq!(text(&settings, "connection", "id"), "Cellar é");
        assert_eq!(
            bytes(&settings, "802-11-wireless", "ssid"),
            "Cellar é".as_bytes()
        );
        assert_eq!(settings["802-11-wireless"]["hidden"], Variant::from(true));
        let security = "802-11-wireless-security";
        assert_eq!(text(&settings, security, "key-mgmt"), "wpa-psk");
        assert_eq!(text(&settings, security, "psk"), "long enough");
        assert!(!settings.contains_key("802-1x"));
        join.security = Security::Open;
        assert_eq!(join.settings().len(), 2);
        join.name = "a".repeat(33);
        assert!(join.missing().is_some());
        join.name.clear();
        assert_eq!(join.missing(), Some("Enter the name of the network"));
    }

    #[test]
    fn a_network_that_only_knows_sae_gets_it() {
        let kind = |only_sae| personal("a", only_sae)["key-mgmt"].try_clone().unwrap();
        assert_eq!(kind(true), Variant::from("sae"));
        assert_eq!(kind(false), Variant::from("wpa-psk"));
    }

    #[test]
    fn an_enterprise_login_checks_the_server_unless_told_otherwise() {
        let mut join = login();
        assert_eq!(join.missing(), None);
        let settings = join.settings();
        assert_eq!(settings.len(), 2);
        let security = "802-11-wireless-security";
        assert_eq!(text(&settings, security, "key-mgmt"), "wpa-eap");
        let known = &settings["802-1x"];
        assert_eq!(known["eap"], Variant::from(vec!["peap"]));
        assert_eq!(text(&settings, "802-1x", "identity"), "ann@example.org");
        assert_eq!(text(&settings, "802-1x", "phase2-auth"), "mschapv2");
        assert_eq!(text(&settings, "802-1x", "password"), "orange");
        assert_eq!(known["system-ca-certs"], Variant::from(true));
        for key in ["anonymous-identity", "domain-suffix-match", "ca-cert"] {
            assert!(!known.contains_key(key), "{key}");
        }
        join.inner = Inner::Pap;
        assert_eq!(text(&join.settings(), "802-1x", "phase2-auth"), "mschapv2");
        join.method = Method::Ttls;
        join.anonymous = "anonymous@example.org".into();
        join.domain = "radius.example.org".into();
        let settings = join.settings();
        assert_eq!(text(&settings, "802-1x", "phase2-auth"), "pap");
        assert_eq!(
            text(&settings, "802-1x", "anonymous-identity"),
            "anonymous@example.org"
        );
        assert_eq!(
            text(&settings, "802-1x", "domain-suffix-match"),
            "radius.example.org"
        );
        join.trust = Trust::Anyone;
        let settings = join.settings();
        for key in ["system-ca-certs", "domain-suffix-match", "ca-cert"] {
            assert!(!settings["802-1x"].contains_key(key), "{key}");
        }
    }

    #[test]
    fn files_of_certificates_have_to_be_there() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("ca.pem");
        let path = file.to_str().unwrap().to_owned();
        let mut join = login();
        join.trust = Trust::File;
        join.authority.clone_from(&path);
        assert!(join.missing().unwrap().contains("authority"));
        std::fs::write(&file, "").unwrap();
        assert_eq!(join.missing(), None);
        let wanted = format!("file://{path}\0").into_bytes();
        assert_eq!(bytes(&join.settings(), "802-1x", "ca-cert"), wanted);
        join.method = Method::Tls;
        join.password = Secret::default();
        assert!(join.missing().unwrap().contains("client"));
        join.certificate.clone_from(&path);
        assert_eq!(join.missing(), None);
        let settings = join.settings();
        assert_eq!(bytes(&settings, "802-1x", "client-cert"), wanted);
        assert_eq!(bytes(&settings, "802-1x", "private-key"), wanted);
        let login = &settings["802-1x"];
        assert!(!login.contains_key("password") && !login.contains_key("phase2-auth"));
        assert_eq!(login["private-key-password-flags"], Variant::from(4_u32));
        join.key = format!("{path}.key");
        assert!(join.missing().unwrap().contains("private key"));
        join.key.clear();
        join.password = secret("pear");
        let settings = join.settings();
        assert_eq!(text(&settings, "802-1x", "private-key-password"), "pear");
    }
}
