use super::profile::{self, Settings, owned};
use crate::bus::Values;
use std::collections::HashMap;
use std::net::IpAddr;
use zbus::Variant;

const LONGEST_NAME: usize = 15;
const KEY: usize = 44;
const EVERYTHING: [&str; 2] = ["0.0.0.0/0", "::/0"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Peer {
    pub key: String,
    pub shared: String,
    pub server: String,
    pub networks: Vec<String>,
    pub alive: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tunnel {
    pub key: String,
    pub addresses: Vec<String>,
    pub servers: Vec<String>,
    pub mtu: Option<u32>,
    pub port: Option<u32>,
    pub mark: Option<u32>,
    pub is_without_routes: bool,
    pub peers: Vec<Peer>,
}

pub fn parts(words: &str) -> Vec<String> {
    let parts = words.split([',', ' ', '\t', '\n']);
    let parts = parts.filter(|part| !part.is_empty());
    parts.map(str::to_owned).collect()
}

fn number(key: &str, words: &str) -> Result<u32, String> {
    let number = match words.strip_prefix("0x") {
        Some(digits) => u32::from_str_radix(digits, 16).ok(),
        None => words.parse().ok(),
    };
    number.ok_or_else(|| format!("{key} is not a number"))
}

fn optional(key: &str, words: &str) -> Result<Option<u32>, String> {
    if words == "off" {
        return Ok(None);
    }
    number(key, words).map(Some)
}

impl Tunnel {
    pub fn read(text: &str) -> Result<Self, String> {
        let mut tunnel = Self::default();
        let mut part = String::new();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            let title = line
                .strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'));
            if let Some(title) = title {
                part = title.to_lowercase();
                if part == "peer" {
                    tunnel.peers.push(Peer::default());
                }
                continue;
            }
            let (key, words) = line.split_once('=').ok_or("This is not a WireGuard file")?;
            let (key, words) = (key.trim(), words.trim());
            match part.as_str() {
                "interface" => tunnel.set(key, words)?,
                "peer" => {
                    if let Some(peer) = tunnel.peers.last_mut() {
                        peer.set(key, words)?;
                    }
                }
                _ => return Err("This is not a WireGuard file".into()),
            }
        }
        Ok(tunnel)
    }

    fn set(&mut self, key: &str, words: &str) -> Result<(), String> {
        match key.to_lowercase().as_str() {
            "privatekey" => self.key = words.into(),
            "address" => self.addresses.extend(parts(words)),
            "dns" => self.servers.extend(parts(words)),
            "mtu" => self.mtu = Some(number(key, words)?),
            "listenport" => self.port = Some(number(key, words)?),
            "fwmark" => self.mark = optional(key, words)?,
            "table" if words == "off" => self.is_without_routes = true,
            "table" if words == "auto" => {}
            "saveconfig" => {}
            "preup" | "postup" | "predown" | "postdown" => {
                return Err(format!(
                    "The file runs commands with {key}. NetworkManager cannot do this. Remove these lines first"
                ));
            }
            _ => return Err(format!("{key} is not supported")),
        }
        Ok(())
    }

    fn mistake(&self) -> Option<String> {
        let is_key = |key: &str| {
            let is_letter = |letter: u8| letter.is_ascii_alphanumeric() || b"+/=".contains(&letter);
            key.len() == KEY && key.ends_with('=') && key.bytes().all(is_letter)
        };
        if !is_key(&self.key) {
            return Some("The private key is not correct".into());
        }
        if self.addresses.is_empty() {
            return Some("The own address is missing".into());
        }
        if self.peers.is_empty() {
            return Some("The server is missing".into());
        }
        for peer in &self.peers {
            if !is_key(&peer.key) {
                return Some("The public key of the server is not correct".into());
            }
            if !(peer.shared.is_empty() || is_key(&peer.shared)) {
                return Some("The shared key is not correct".into());
            }
            if peer.networks.is_empty() {
                return Some("The networks behind the server are missing".into());
            }
            let has_port = |server: &str| {
                let port = server.rsplit_once(':').map(|(_, port)| port);
                port.is_some_and(|port| port.parse::<u16>().is_ok_and(|port| port > 0))
            };
            if !(peer.server.is_empty() || has_port(&peer.server)) {
                return Some("The server needs a port, such as vpn.example.org:51820".into());
            }
        }
        None
    }

    fn family(&self, is_v4: bool) -> Result<Values, String> {
        let mut own = Vec::new();
        for one in &self.addresses {
            let (address, length) = one.split_once('/').unwrap_or((one, ""));
            let address: IpAddr = address
                .parse()
                .map_err(|_| format!("{one} is not an address"))?;
            let longest = if address.is_ipv4() { 32 } else { 128 };
            let length = if length.is_empty() {
                Some(longest)
            } else {
                length.parse().ok().filter(|length| *length <= longest)
            };
            let length = length.ok_or_else(|| format!("{one} is not an address"))?;
            if address.is_ipv4() == is_v4 {
                let one: HashMap<&str, Variant<'_>> = HashMap::from([
                    ("address", address.to_string().into()),
                    ("prefix", length.into()),
                ]);
                own.push(one);
            }
        }
        let is_address = |server: &&String| server.parse::<IpAddr>().is_ok();
        let (servers, mut domains): (Vec<&String>, Vec<&String>) =
            self.servers.iter().partition(is_address);
        let everywhere = "~".to_owned();
        if domains.is_empty() {
            domains.push(&everywhere);
        }
        let fits = |server: &&&String| {
            let server = server.parse::<IpAddr>();
            server.is_ok_and(|server| server.is_ipv4() == is_v4)
        };
        let servers: Vec<&str> = servers
            .iter()
            .filter(fits)
            .map(|server| server.as_str())
            .collect();
        let mut values = Values::new();
        if own.is_empty() {
            values.insert("method".into(), owned("disabled")?);
            return Ok(values);
        }
        values.insert("method".into(), owned("manual")?);
        values.insert("address-data".into(), owned(own)?);
        if !servers.is_empty() {
            let domains: Vec<&str> = domains.into_iter().map(String::as_str).collect();
            values.insert("dns-data".into(), owned(servers)?);
            values.insert("dns-search".into(), owned(domains)?);
        }
        Ok(values)
    }

    pub fn settings(&self, name: &str, interface: &str, uuid: &str) -> Result<Settings, String> {
        if let Some(mistake) = self.mistake() {
            return Err(mistake);
        }
        let mut peers = Vec::new();
        for peer in &self.peers {
            let networks: Vec<&str> = peer.networks.iter().map(String::as_str).collect();
            let mut one: HashMap<&str, Variant<'_>> = HashMap::from([
                ("public-key", peer.key.as_str().into()),
                ("allowed-ips", networks.into()),
            ]);
            if !peer.server.is_empty() {
                one.insert("endpoint", peer.server.as_str().into());
            }
            if !peer.shared.is_empty() {
                one.insert("preshared-key", peer.shared.as_str().into());
                one.insert("preshared-key-flags", 0_u32.into());
            }
            if let Some(alive) = peer.alive {
                one.insert("persistent-keepalive", alive.into());
            }
            peers.push(one);
        }
        let mut own = Values::from([
            ("private-key".to_owned(), owned(self.key.as_str())?),
            ("peers".to_owned(), owned(peers)?),
        ]);
        for (key, value) in [
            ("mtu", self.mtu),
            ("listen-port", self.port),
            ("fwmark", self.mark),
        ] {
            if let Some(value) = value {
                own.insert(key.into(), owned(value)?);
            }
        }
        if self.is_without_routes {
            own.insert("peer-routes".into(), owned(false)?);
        }
        let connection = profile::tunnel(name, uuid, interface)?;
        Ok(Settings::from([
            ("connection".to_owned(), connection),
            ("wireguard".to_owned(), own),
            ("ipv4".to_owned(), self.family(true)?),
            ("ipv6".to_owned(), self.family(false)?),
        ]))
    }
}

impl Peer {
    fn set(&mut self, key: &str, words: &str) -> Result<(), String> {
        match key.to_lowercase().as_str() {
            "publickey" => self.key = words.into(),
            "presharedkey" => self.shared = words.into(),
            "allowedips" => self.networks.extend(parts(words)),
            "endpoint" => self.server = words.into(),
            "persistentkeepalive" => self.alive = optional(key, words)?,
            _ => return Err(format!("{key} is not supported")),
        }
        Ok(())
    }
}

pub fn by_hand(word: &dyn Fn(&str) -> String) -> Tunnel {
    let networks = parts(&word("networks"));
    let networks = if networks.is_empty() {
        EVERYTHING.map(str::to_owned).into()
    } else {
        networks
    };
    Tunnel {
        key: word("private").trim().into(),
        addresses: parts(&word("address")),
        servers: parts(&word("dns")),
        peers: vec![Peer {
            key: word("public").trim().into(),
            shared: word("shared").trim().into(),
            server: word("server").trim().into(),
            networks,
            alive: None,
        }],
        ..Tunnel::default()
    }
}

pub fn interface(name: &str, used: &[String]) -> String {
    let is_plain = |letter: &char| letter.is_ascii_alphanumeric() || "-_".contains(*letter);
    let plain: String = name.to_lowercase().chars().filter(is_plain).collect();
    let plain = if plain.is_empty() { "wg" } else { &plain };
    let cut = |length: usize| plain.chars().take(length).collect::<String>();
    let is_free = |name: &String| !used.contains(name);
    let first = cut(LONGEST_NAME);
    let others = (1..).map(|at: u32| {
        let at = at.to_string();
        cut(LONGEST_NAME - at.len()) + &at
    });
    std::iter::once(first)
        .chain(others)
        .find(is_free)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::{tables, text};

    fn key(letter: char) -> String {
        format!("{}=", letter.to_string().repeat(43))
    }

    fn file() -> String {
        format!(
            "[Interface]\nPrivateKey = {}\nAddress = 10.8.0.2/24, fd00:8::2/64\naddress = 10.9.0.2\n\
            DNS = 10.8.0.1, fd00:8::1 # near\nMTU = 1400\nSaveConfig = true\nFwMark = 0x20\n\n\
            [Peer]\nPublicKey = {}\nPresharedKey = {}\nAllowedIPs = 0.0.0.0/0, ::/0\n\
            Endpoint = vpn.example.org:51820\nPersistentKeepalive = 25\n",
            key('a'),
            key('b'),
            key('c')
        )
    }

    fn list(values: &Values, key: &str) -> Vec<String> {
        let list = values.get(key).cloned().map(Vec::<String>::try_from);
        list.and_then(Result::ok).unwrap_or_default()
    }

    #[test]
    fn a_file_becomes_a_profile_that_waits() {
        let tunnel = Tunnel::read(&file()).unwrap();
        let settings = tunnel.settings("Office", "office", "u-1").unwrap();
        let connection = &settings["connection"];
        assert_eq!(text(connection, "type").as_deref(), Some("wireguard"));
        assert_eq!(
            text(connection, "interface-name").as_deref(),
            Some("office")
        );
        assert_eq!(crate::bus::truth(connection, "autoconnect"), Some(false));
        let own = &settings["wireguard"];
        assert_eq!(text(own, "private-key"), Some(key('a')));
        assert_eq!(crate::bus::number(own, "mtu"), Some(1400));
        assert_eq!(crate::bus::number(own, "fwmark"), Some(32));
        let peers = tables(own, "peers");
        assert_eq!(peers.len(), 1);
        assert_eq!(text(&peers[0], "preshared-key"), Some(key('c')));
        assert_eq!(list(&peers[0], "allowed-ips"), EVERYTHING);
        for (family, count, server) in [("ipv4", 2, "10.8.0.1"), ("ipv6", 1, "fd00:8::1")] {
            let values = &settings[family];
            assert_eq!(text(values, "method").as_deref(), Some("manual"));
            assert_eq!(tables(values, "address-data").len(), count);
            assert_eq!(list(values, "dns-data"), [server]);
            assert_eq!(list(values, "dns-search"), ["~"]);
        }
    }

    #[test]
    fn a_family_without_an_address_is_off() {
        let one = file()
            .replace(", fd00:8::2/64", "")
            .replace("fd00:8::1", "corp.example");
        let settings = Tunnel::read(&one).unwrap().settings("A", "a", "u").unwrap();
        assert_eq!(
            text(&settings["ipv6"], "method").as_deref(),
            Some("disabled")
        );
        assert_eq!(list(&settings["ipv4"], "dns-search"), ["corp.example"]);
    }

    #[test]
    fn a_file_that_cannot_be_used_is_refused() {
        let whole = file();
        for (from, to, wanted) in [
            ("MTU = 1400", "PostUp = iptables -F", "commands"),
            ("MTU = 1400", "Jc = 4", "Jc is not supported"),
            ("MTU = 1400", "MTU = big", "MTU is not a number"),
            ("10.8.0.2/24", "10.8.0.2/99", "is not an address"),
            (":51820", "", "needs a port"),
            ("[Interface]", "client", "not a WireGuard file"),
        ] {
            let text = whole.replace(from, to);
            let read = Tunnel::read(&text).and_then(|tunnel| tunnel.settings("A", "a", "u"));
            let error = read.unwrap_err();
            assert!(error.contains(wanted), "{to}: {error}");
        }
        let short = whole.replace(&key('b'), "short");
        let error = Tunnel::read(&short).unwrap().settings("A", "a", "u");
        assert!(error.unwrap_err().contains("public key"));
    }

    #[test]
    fn a_vpn_can_be_typed() {
        let word = |id: &str| match id {
            "private" => key('a'),
            "public" => format!(" {} ", key('b')),
            "server" => "10.0.0.1:51820".into(),
            "address" => "10.8.0.2/32".into(),
            _ => String::new(),
        };
        let tunnel = by_hand(&word);
        assert_eq!(tunnel.peers[0].networks, EVERYTHING);
        assert!(tunnel.settings("A", "a", "u").is_ok());
    }

    #[test]
    fn the_interface_has_a_free_name() {
        let used = ["office".to_owned(), "averyveryverylo".into()];
        assert_eq!(interface("Office", &used), "office1");
        assert_eq!(
            interface("A very very very long name", &used),
            "averyveryveryl1"
        );
        assert_eq!(interface("Büro é", &[]), "bro");
        assert_eq!(interface("é", &[]), "wg");
    }
}
