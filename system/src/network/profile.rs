use super::manager::{Kind, Profile};
use crate::bus::{Values, number, tables, text, truth};
use serde_json::Value;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use zbus::{OwnedVariant, Variant};
use zestshell_settings_protocol::{Button, Choice, Field, Group, Kind as Type, Tab};

pub type Settings = HashMap<String, Values>;

pub const CABLE: &str = "802-3-ethernet";
pub const WIRELESS: &str = "802-11-wireless";
const MAGIC_PACKET: u32 = 0x40;
const USUAL_WAKE: u32 = 1;
const LONGEST_NAME: usize = 32;
const WITHOUT_RECONNECT: [&str; 2] = ["name", "auto"];

struct Family {
    group: &'static str,
    key: &'static str,
    name: &'static str,
    longest: u32,
    methods: &'static [(&'static str, &'static str)],
}

const V4: Family = Family {
    group: "ipv4",
    key: "v4-",
    name: "IPv4",
    longest: 32,
    methods: &[
        ("auto", "Automatic (DHCP)"),
        ("manual", "Manual"),
        ("link-local", "Only between two computers"),
        ("shared", "Share the connection of this computer"),
        ("disabled", "Off"),
    ],
};

const V6: Family = Family {
    group: "ipv6",
    key: "v6-",
    name: "IPv6",
    longest: 128,
    methods: &[
        ("auto", "Automatic"),
        ("dhcp", "Automatic, only DHCP"),
        ("manual", "Manual"),
        ("link-local", "Only between two computers"),
        ("shared", "Share the connection of this computer"),
        ("ignore", "Not managed"),
        ("disabled", "Off"),
    ],
};

pub fn owned<'a>(value: impl Into<Variant<'a>>) -> Result<OwnedVariant, String> {
    OwnedVariant::try_from(value.into()).map_err(|error| error.to_string())
}

fn connection(name: &str, uuid: &str, kind: &str) -> Result<Values, String> {
    Ok(Values::from([
        ("id".to_owned(), owned(name)?),
        ("uuid".to_owned(), owned(uuid)?),
        ("type".to_owned(), owned(kind)?),
        ("autoconnect".to_owned(), owned(false)?),
    ]))
}

pub fn cable(name: &str, uuid: &str) -> Result<Settings, String> {
    Ok(Settings::from([
        ("connection".to_owned(), connection(name, uuid, CABLE)?),
        (CABLE.to_owned(), Values::new()),
    ]))
}

pub fn tunnel(name: &str, uuid: &str, interface: &str) -> Result<Values, String> {
    let mut all = connection(name, uuid, "wireguard")?;
    all.insert("interface-name".into(), owned(interface)?);
    Ok(all)
}

pub fn password(words: &str, only_sae: bool) -> Result<Settings, String> {
    let is_key = words.len() == 64 && words.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !(is_key || (8..=63).contains(&words.len())) {
        return Err("The password has 8 to 63 characters".into());
    }
    let kind = if only_sae { "sae" } else { "wpa-psk" };
    let guard = Values::from([
        ("key-mgmt".to_owned(), owned(kind)?),
        ("psk".to_owned(), owned(words)?),
    ]);
    Ok(Settings::from([(
        "802-11-wireless-security".to_owned(),
        guard,
    )]))
}

pub fn hidden(name: &str, words: Option<&str>) -> Result<Settings, String> {
    if name.len() > LONGEST_NAME {
        return Err("The name is too long. It has up to 32 bytes".into());
    }
    let mut all = words.map_or_else(|| Ok(Settings::new()), |words| password(words, false))?;
    let wireless = Values::from([
        ("ssid".to_owned(), owned(name.as_bytes().to_vec())?),
        ("mode".to_owned(), owned("infrastructure")?),
        ("hidden".to_owned(), owned(true)?),
    ]);
    let connection = Values::from([
        ("id".to_owned(), owned(name)?),
        ("type".to_owned(), owned(WIRELESS)?),
    ]);
    all.insert("connection".into(), connection);
    all.insert(WIRELESS.into(), wireless);
    Ok(all)
}

fn choice(id: &str, label: &str, value: &str, usual: &str, known: &[(&str, &str)]) -> Field {
    let mut options = Choice::list(known);
    if !known.iter().any(|(option, _)| *option == value) {
        options.push(Choice::new(value, value));
    }
    Field::choice(id, label, value, usual, options)
}

fn servers(values: &Values) -> Vec<String> {
    if let Some(servers) = values.get("dns-data").cloned() {
        return Vec::<String>::try_from(servers).unwrap_or_default();
    }
    let Some(old) = values.get("dns").cloned() else {
        return Vec::new();
    };
    if let Ok(numbers) = Vec::<u32>::try_from(old.clone()) {
        let servers = numbers
            .into_iter()
            .map(|one| Ipv4Addr::from(one.to_ne_bytes()));
        return servers.map(|server| server.to_string()).collect();
    }
    let servers = Vec::<Vec<u8>>::try_from(old).unwrap_or_default();
    let servers = servers
        .into_iter()
        .filter_map(|one| <[u8; 16]>::try_from(one).ok());
    servers.map(|one| Ipv6Addr::from(one).to_string()).collect()
}

fn addresses(values: &Values) -> Vec<String> {
    let tables = tables(values, "address-data");
    let address = |one: &Values| {
        Some(format!(
            "{}/{}",
            text(one, "address")?,
            number(one, "prefix")?
        ))
    };
    tables.iter().filter_map(address).collect()
}

fn family(id: &dyn Fn(&str) -> String, family: &Family, values: &Values) -> Vec<Field> {
    let id = |key: &str| id(&format!("{}{key}", family.key));
    let method = text(values, "method").unwrap_or_else(|| "auto".into());
    let example = if family.longest == 32 {
        "192.168.1.20/24"
    } else {
        "fd00::20/64"
    };
    let gateway = text(values, "gateway").unwrap_or_default();
    let own = addresses(values).join(", ");
    let is_set = |key: &str| truth(values, key).unwrap_or(false);
    let mut with_own = vec!["manual", "shared"];
    if !own.is_empty() {
        with_own.push(&method);
    }
    let chosen = id("method");
    let with_servers = ["auto", "dhcp", "manual"];
    vec![
        choice(&chosen, "Addresses", &method, "auto", family.methods),
        Field::text(&id("addresses"), "Own addresses", &own, "")
            .help(format!(
                "For Manual. With the length of the network, such as {example}"
            ))
            .when(&chosen, &with_own),
        Field::text(&id("gateway"), "Gateway", &gateway, "")
            .help("For Manual.")
            .when(&chosen, &with_own),
        Field::text(&id("dns"), "DNS servers", &servers(values).join(", "), "")
            .help("Empty uses those of the network.")
            .when(&chosen, &with_servers),
        Field::toggle(
            &id("own-dns"),
            "Use only these DNS servers",
            is_set("ignore-auto-dns"),
            false,
        )
        .when(&chosen, &with_servers[..2]),
        Field::toggle(
            &id("local"),
            "Only for the addresses of this network",
            is_set("never-default"),
            false,
        )
        .help("Everything else uses another connection."),
    ]
}

fn wireless(id: &dyn Fn(&str) -> String, values: &Values) -> Vec<Field> {
    let bands = [
        ("", "Automatic"),
        ("bg", "2.4 GHz"),
        ("a", "5 GHz"),
        ("6GHz", "6 GHz"),
    ];
    let band = text(values, "band").unwrap_or_default();
    let is_hidden = truth(values, "hidden").unwrap_or(false);
    vec![
        choice(&id("band"), "Band", &band, "", &bands),
        Field::toggle(
            &id("hidden"),
            "The network does not show its name",
            is_hidden,
            false,
        ),
    ]
}

fn hardware(id: &dyn Fn(&str) -> String, values: &Values) -> Vec<Field> {
    let own = [
        ("", "Usual"),
        ("permanent", "The one of the card"),
        ("random", "Another one each time"),
        ("stable", "An own one for this connection"),
    ];
    let mac = text(values, "assigned-mac-address").unwrap_or_default();
    let mtu = number(values, "mtu").filter(|mtu| *mtu > 0);
    let mtu = mtu.map(|mtu| mtu.to_string()).unwrap_or_default();
    vec![
        choice(&id("mac"), "MAC address", &mac, "", &own),
        Field::text(&id("mtu"), "MTU", &mtu, "").help("Empty is automatic."),
    ]
}

pub fn tabs(part: &str, profile: &Profile) -> Vec<Tab> {
    let none = Values::new();
    let settings = |name: &str| profile.settings.get(name).unwrap_or(&none);
    let id = |key: &str| format!("{part}.at.{}.{key}", profile.uuid);
    let connection = settings("connection");
    let name = Value::from(profile.name.as_str());
    let mut fields = vec![Field::new(
        &id("name"),
        "Name",
        name,
        Value::Null,
        Type::Text,
    )];
    if profile.kind != Kind::Vpn || text(connection, "type").as_deref() == Some("wireguard") {
        let is_auto = truth(connection, "autoconnect").unwrap_or(true);
        fields.push(Field::toggle(
            &id("auto"),
            "Connect by itself",
            is_auto,
            true,
        ));
    }
    let metered = connection
        .get("metered")
        .and_then(|value| value.downcast_ref::<i32>().ok());
    let metered = match metered {
        Some(1) => "yes",
        Some(2) => "no",
        _ => "auto",
    };
    let known = [("auto", "Automatic"), ("yes", "Yes"), ("no", "No")];
    let metered = choice(&id("metered"), "Limited data", metered, "auto", &known);
    fields.push(metered.help("Programs that follow this load less over it."));
    let mut card = Vec::new();
    match profile.kind {
        Kind::Cable => {
            let cable = settings(CABLE);
            let wake = number(cable, "wake-on-lan").unwrap_or(USUAL_WAKE);
            card.extend(hardware(&id, cable));
            let is_on = wake & MAGIC_PACKET != 0;
            let wake = Field::toggle(
                &id("wake"),
                "Wake this computer over the network",
                is_on,
                false,
            );
            card.push(wake.help("With a magic packet."));
        }
        Kind::Wifi => {
            card.extend(wireless(&id, settings(WIRELESS)));
            card.extend(hardware(&id, settings(WIRELESS)));
        }
        Kind::Vpn => {}
    }
    let forget = Button::new(format!("{part}.forget.{}", profile.uuid), "Forget");
    let about = "It is deleted with its password.";
    let forget = Field::buttons(&id("forget"), "Forget this connection", vec![forget]).help(about);
    let group = |title: &str, fields: Vec<Field>| {
        let group = Group::new(title, fields);
        if profile.is_own { group } else { group.admin() }
    };
    let mut general = vec![group("", fields)];
    if !card.is_empty() {
        general.push(group("Hardware", card));
    }
    general.push(group("", vec![forget]));
    let addresses = |one: &Family| {
        let fields = family(&id, one, settings(one.group));
        Tab::new(one.name, vec![group("", fields)])
    };
    vec![addresses(&V4), addresses(&V6), Tab::new("General", general)]
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    let parts = text.split([',', ';', ' ', '\n']);
    parts.map(str::trim).filter(|part| !part.is_empty())
}

fn address(text: &str, family: &Family) -> Result<IpAddr, String> {
    let address: Option<IpAddr> = text.parse().ok();
    let fits = |address: &IpAddr| address.is_ipv4() == (family.longest == 32);
    let address = address.filter(fits);
    address.ok_or_else(|| format!("{text} is not an {} address", family.name))
}

fn with_length(
    text: &str,
    family: &Family,
) -> Result<HashMap<&'static str, Variant<'static>>, String> {
    let wrong = || {
        format!(
            "{text} needs the length of its network, such as {text}/{}",
            family.longest * 3 / 4
        )
    };
    let (start, length) = text.split_once('/').ok_or_else(wrong)?;
    let address = address(start, family)?.to_string();
    let length: Option<u32> = length.parse().ok();
    let length = length.filter(|length| (1..=family.longest).contains(length));
    let length = length.ok_or_else(|| {
        format!(
            "{text}: the length of the network is between 1 and {}",
            family.longest
        )
    })?;
    Ok(HashMap::from([
        ("address", address.into()),
        ("prefix", length.into()),
    ]))
}

fn put_servers(
    values: &mut Values,
    wanted: &str,
    family: &Family,
    has_new_keys: bool,
) -> Result<(), String> {
    let mut plain = Vec::new();
    for server in words(wanted) {
        if !server.contains("://") {
            let end = server.find('#').unwrap_or(server.len());
            plain.push(address(&server[..end], family)?);
        }
    }
    values.remove("dns");
    values.remove("dns-data");
    if has_new_keys {
        let servers: Vec<&str> = words(wanted).collect();
        values.insert("dns-data".into(), owned(servers)?);
        return Ok(());
    }
    let old = if family.longest == 32 {
        let bytes = plain.iter().filter_map(|server| match server {
            IpAddr::V4(server) => Some(u32::from_ne_bytes(server.octets())),
            IpAddr::V6(_) => None,
        });
        owned(bytes.collect::<Vec<_>>())?
    } else {
        let bytes = plain.iter().filter_map(|server| match server {
            IpAddr::V6(server) => Some(server.octets().to_vec()),
            IpAddr::V4(_) => None,
        });
        owned(bytes.collect::<Vec<_>>())?
    };
    values.insert("dns".into(), old);
    Ok(())
}

fn change_family(
    settings: &mut Settings,
    family: &Family,
    changes: &HashMap<&str, &Value>,
    has_new_keys: bool,
) -> Result<(), String> {
    let values = settings.entry(family.group.into()).or_default();
    values.remove("addresses");
    values.remove("routes");
    let change = |key: &str| {
        changes
            .get(format!("{}{key}", family.key).as_str())
            .copied()
    };
    let words_of = |key: &str| change(key).map(|value| value.as_str().unwrap_or_default().trim());
    let before = text(values, "method").unwrap_or_else(|| "auto".into());
    let method = words_of("method").map_or_else(|| before.clone(), str::to_owned);
    values.insert("method".into(), owned(method.as_str())?);
    if let Some(wanted) = words_of("addresses") {
        let all: Result<Vec<_>, String> =
            words(wanted).map(|one| with_length(one, family)).collect();
        values.insert("address-data".into(), owned(all?)?);
    } else if method != before && method != "manual" {
        values.remove("address-data");
        values.remove("gateway");
    }
    match words_of("gateway") {
        Some("") => {
            values.remove("gateway");
        }
        Some(wanted) => {
            let gateway = address(wanted, family)?.to_string();
            values.insert("gateway".into(), owned(gateway)?);
        }
        None => {}
    }
    if let Some(wanted) = words_of("dns") {
        put_servers(values, wanted, family, has_new_keys)?;
    }
    for (key, name) in [("own-dns", "ignore-auto-dns"), ("local", "never-default")] {
        if let Some(wanted) = change(key) {
            values.insert(name.into(), owned(*wanted == true)?);
        }
    }
    if matches!(method.as_str(), "link-local" | "disabled" | "ignore") {
        for key in ["address-data", "gateway", "dns", "dns-data", "dns-search"] {
            values.remove(key);
        }
    }
    let has_address = !tables(values, "address-data").is_empty();
    if method == "manual" && !has_address {
        return Err(format!("{} needs an address for Manual", family.name));
    }
    if !has_address && values.contains_key("gateway") {
        return Err(format!("{} needs an address for the gateway", family.name));
    }
    Ok(())
}

fn change_hardware(values: &mut Values, key: &str, wanted: &str) -> Result<(), String> {
    match key {
        "mac" => {
            values.remove("cloned-mac-address");
            values.remove("assigned-mac-address");
            if !wanted.is_empty() {
                values.insert("assigned-mac-address".into(), owned(wanted)?);
            }
        }
        "band" => {
            values.remove("channel");
            values.remove("band");
            if !wanted.is_empty() {
                values.insert("band".into(), owned(wanted)?);
            }
        }
        _ => {
            let mtu = if wanted.is_empty() {
                Some(0)
            } else {
                wanted.parse::<u32>().ok()
            };
            let mtu = mtu.filter(|mtu| *mtu == 0 || (68..=65535).contains(mtu));
            let mtu = mtu.ok_or("The MTU is a number between 68 and 65535")?;
            values.insert("mtu".into(), owned(mtu)?);
        }
    }
    Ok(())
}

pub fn change(
    settings: &mut Settings,
    changes: &HashMap<&str, &Value>,
    has_new_keys: bool,
) -> Result<(), String> {
    let hardware = if settings.contains_key(WIRELESS) {
        WIRELESS
    } else {
        CABLE
    };
    for (key, value) in changes {
        let wanted = value.as_str().unwrap_or_default().trim();
        let mut put = |group: &str, key: &str, value: OwnedVariant| {
            settings
                .entry(group.into())
                .or_default()
                .insert(key.into(), value);
        };
        match *key {
            "name" if wanted.is_empty() => return Err("Enter a name for the connection".into()),
            "name" => put("connection", "id", owned(wanted)?),
            "auto" => put("connection", "autoconnect", owned(**value == true)?),
            "metered" => {
                let metered = match wanted {
                    "yes" => 1,
                    "no" => 2,
                    _ => 0,
                };
                put("connection", "metered", owned(metered)?);
            }
            "hidden" => put(WIRELESS, "hidden", owned(**value == true)?),
            "wake" => {
                let wake = if **value == true {
                    MAGIC_PACKET
                } else {
                    USUAL_WAKE
                };
                put(CABLE, "wake-on-lan", owned(wake)?);
            }
            "mac" | "band" | "mtu" => {
                change_hardware(settings.entry(hardware.into()).or_default(), key, wanted)?;
            }
            key if key.starts_with(V4.key) || key.starts_with(V6.key) => {}
            key => return Err(format!("{key} is not known")),
        }
    }
    for family in [&V4, &V6] {
        if changes.keys().any(|key| key.starts_with(family.key)) {
            change_family(settings, family, changes, has_new_keys)?;
        }
    }
    Ok(())
}

pub fn needs_reconnect(changes: &HashMap<&str, &Value>) -> bool {
    changes.keys().any(|key| !WITHOUT_RECONNECT.contains(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zestshell_settings_protocol::{Description, Item, PROTOCOL, Page};

    fn table(pairs: Vec<(&str, Variant<'_>)>) -> Values {
        let pairs = pairs.into_iter();
        pairs
            .map(|(key, value)| (key.to_owned(), owned(value).unwrap()))
            .collect()
    }

    fn cable() -> Settings {
        let one = HashMap::from([
            ("address", Variant::from("10.0.0.2")),
            ("prefix", 24_u32.into()),
        ]);
        Settings::from([
            (
                "connection".into(),
                table(vec![("id", "Desk".into()), ("type", CABLE.into())]),
            ),
            (CABLE.into(), table(vec![("mtu", 1400_u32.into())])),
            (
                "ipv4".into(),
                table(vec![
                    ("method", "manual".into()),
                    ("address-data", vec![one].into()),
                    ("addresses", vec![vec![1_u32, 24, 0]].into()),
                    ("gateway", "10.0.0.1".into()),
                    ("dns", vec![u32::from_ne_bytes([1, 1, 1, 1])].into()),
                    ("may-fail", false.into()),
                ]),
            ),
        ])
    }

    fn changed(settings: &mut Settings, wanted: &Value, has_new_keys: bool) -> Result<(), String> {
        let wanted = wanted.as_object().unwrap().iter();
        change(
            settings,
            &wanted.map(|(key, value)| (key.as_str(), value)).collect(),
            has_new_keys,
        )
    }

    fn value<'a>(groups: &'a [Group], key: &str) -> &'a Value {
        let mut fields = groups.iter().flat_map(|group| &group.fields);
        &fields
            .find(|field| field.id == format!("network.at.u-1.{key}"))
            .unwrap()
            .value
    }

    fn shown(settings: Settings, kind: Kind) -> Vec<Group> {
        let profile = Profile {
            uuid: "u-1".into(),
            name: "Desk".into(),
            kind,
            settings,
            ..Profile::default()
        };
        let mut page = Page::new("Network", Vec::new());
        page.items = vec![Item::new("one", "Desk", tabs("network", &profile))];
        let groups = page.all_groups().cloned().collect();
        let known = Description {
            protocol: PROTOCOL,
            pages: vec![page],
            ..Description::default()
        };
        assert_eq!(known.mistakes(), Vec::<String>::new());
        groups
    }

    #[test]
    fn a_password_is_checked_before_it_is_used() {
        let guard = |words: &str, only_sae| {
            let all = password(words, only_sae)?;
            let guard = &all["802-11-wireless-security"];
            Ok::<_, String>((text(guard, "key-mgmt"), text(guard, "psk")))
        };
        let (kind, words) = guard("long enough", false).unwrap();
        assert_eq!(kind.as_deref(), Some("wpa-psk"));
        assert_eq!(words.as_deref(), Some("long enough"));
        assert_eq!(
            guard("long enough", true).unwrap().0.as_deref(),
            Some("sae")
        );
        assert!(guard(&"a".repeat(64), false).is_ok());
        assert!(guard(&"z".repeat(64), false).is_err() && guard("short", false).is_err());
        let all = hidden("Cellar é", None).unwrap();
        assert_eq!(truth(&all[WIRELESS], "hidden"), Some(true));
        assert!(!all.contains_key("802-11-wireless-security"));
        assert!(hidden(&"é".repeat(17), None).is_err());
        assert_eq!(hidden("Cellar", Some("long enough")).unwrap().len(), 3);
    }

    #[test]
    fn a_connection_is_shown_with_its_values() {
        let groups = shown(cable(), Kind::Cable);
        for (key, wanted) in [
            ("name", json!("Desk")),
            ("auto", json!(true)),
            ("metered", json!("auto")),
            ("mtu", json!("1400")),
            ("wake", json!(false)),
            ("v4-method", json!("manual")),
            ("v4-addresses", json!("10.0.0.2/24")),
            ("v4-gateway", json!("10.0.0.1")),
            ("v4-dns", json!("1.1.1.1")),
            ("v6-method", json!("auto")),
        ] {
            assert_eq!(*value(&groups, key), wanted, "{key}");
        }
        assert!(groups.iter().all(|group| group.admin));
        let usable = |groups: &[Group], key: &str, method: &str| {
            let id = format!("network.at.u-1.{key}");
            let mut fields = groups.iter().flat_map(|group| &group.fields);
            let field = fields.find(|field| field.id == id).unwrap();
            let when = field.when.as_ref().unwrap();
            when.values.iter().any(|value| value == method)
        };
        assert!(usable(&groups, "v4-addresses", "manual"));
        assert!(!usable(&groups, "v4-addresses", "auto"));
        assert!(!usable(&groups, "v6-gateway", "auto"));
        assert!(!usable(&groups, "v4-dns", "disabled"));
        let mut odd = cable();
        odd.get_mut("ipv4")
            .unwrap()
            .insert("method".into(), owned("future").unwrap());
        let mac = owned("02:00:00:00:00:01").unwrap();
        odd.get_mut(CABLE)
            .unwrap()
            .insert("assigned-mac-address".into(), mac);
        let groups = shown(odd, Kind::Cable);
        assert_eq!(*value(&groups, "v4-method"), "future");
        assert_eq!(*value(&groups, "mac"), "02:00:00:00:00:01");
        shown(Settings::new(), Kind::Wifi);
        shown(Settings::new(), Kind::Vpn);
    }

    #[test]
    fn own_addresses_and_servers_are_written_and_the_rest_is_kept() {
        let mut settings = cable();
        let wanted = json!({
            "v4-addresses": "192.168.1.20/24; 192.168.1.21/24",
            "v4-gateway": " 192.168.1.1 ",
            "v4-dns": "9.9.9.9#dns.quad9.net 1.1.1.1",
            "v6-method": "disabled",
            "name": "Office",
            "wake": true,
            "mtu": "",
        });
        changed(&mut settings, &wanted, true).unwrap();
        let v4 = &settings["ipv4"];
        assert_eq!(addresses(v4), ["192.168.1.20/24", "192.168.1.21/24"]);
        assert_eq!(text(v4, "gateway").as_deref(), Some("192.168.1.1"));
        assert_eq!(servers(v4), ["9.9.9.9#dns.quad9.net", "1.1.1.1"]);
        assert_eq!(truth(v4, "may-fail"), Some(false));
        assert!(!v4.contains_key("addresses") && !v4.contains_key("dns"));
        assert_eq!(
            text(&settings["ipv6"], "method").as_deref(),
            Some("disabled")
        );
        assert_eq!(
            text(&settings["connection"], "id").as_deref(),
            Some("Office")
        );
        assert_eq!(
            text(&settings["connection"], "type").as_deref(),
            Some(CABLE)
        );
        assert_eq!(number(&settings[CABLE], "wake-on-lan"), Some(MAGIC_PACKET));
        assert_eq!(number(&settings[CABLE], "mtu"), Some(0));
    }

    #[test]
    fn old_versions_get_servers_as_numbers() {
        let mut settings = cable();
        let wanted = json!({"v4-dns": "9.9.9.9", "v6-dns": "2620:fe::fe"});
        changed(&mut settings, &wanted, false).unwrap();
        for (group, server) in [("ipv4", "9.9.9.9"), ("ipv6", "2620:fe::fe")] {
            assert!(!settings[group].contains_key("dns-data"));
            assert_eq!(servers(&settings[group]), [server]);
        }
    }

    #[test]
    fn a_change_to_automatic_removes_the_own_addresses() {
        let mut settings = cable();
        changed(&mut settings, &json!({"v4-method": "auto"}), true).unwrap();
        assert!(addresses(&settings["ipv4"]).is_empty());
        assert!(!settings["ipv4"].contains_key("gateway"));
        assert_eq!(servers(&settings["ipv4"]), ["1.1.1.1"]);
        let mut settings = cable();
        changed(&mut settings, &json!({"v4-method": "disabled"}), true).unwrap();
        assert!(servers(&settings["ipv4"]).is_empty());
        let mut settings = cable();
        changed(&mut settings, &json!({"auto": false}), true).unwrap();
        assert_eq!(addresses(&settings["ipv4"]), ["10.0.0.2/24"]);
        assert!(settings["ipv4"].contains_key("addresses"));
    }

    #[test]
    fn mistakes_are_told_before_anything_is_saved() {
        for (wanted, words) in [
            (json!({"v4-addresses": "10.0.0.2"}), "needs the length"),
            (json!({"v4-addresses": "10.0.0.2/33"}), "between 1 and 32"),
            (json!({"v4-addresses": "fd00::1/64"}), "not an IPv4"),
            (json!({"v4-addresses": ""}), "needs an address for Manual"),
            (
                json!({"v4-method": "auto", "v4-gateway": "10.0.0.1"}),
                "for the gateway",
            ),
            (json!({"v4-dns": "one.one"}), "one.one is not"),
            (json!({"v6-dns": "1.1.1.1"}), "not an IPv6"),
            (json!({"mtu": "20"}), "MTU"),
            (json!({"name": " "}), "name"),
            (json!({"colour": "red"}), "not known"),
        ] {
            let problem = changed(&mut cable(), &wanted, true).unwrap_err();
            assert!(problem.contains(words), "{wanted}: {problem}");
        }
    }

    #[test]
    fn only_changes_of_the_link_need_a_new_connection() {
        let value = json!(true);
        assert!(!needs_reconnect(&HashMap::from([
            ("name", &value),
            ("auto", &value)
        ])));
        assert!(needs_reconnect(&HashMap::from([
            ("name", &value),
            ("v4-dns", &value)
        ])));
    }
}
