use super::NOTHING;
use super::manager::{CONNECTED, Card, Found, Kind};
use std::net::{IpAddr, Ipv6Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};
use zestshell_settings_protocol::{Health, Step};

const NEIGHBOURS: &str = "/proc/net/arp";
const DNS: u16 = 53;
const WAIT: Duration = Duration::from_millis(400);
const TRIES: usize = 2;
const NO_INTERNET: u32 = 1;
const LOGIN: u32 = 2;
const LIMITED: u32 = 3;
const INTERNET: u32 = 4;
const QUESTION: [u8; 17] = [0x5a, 0x57, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1];
const ANSWER: u8 = 0x80;

fn is_near(neighbours: &str, gateway: &str) -> Option<bool> {
    let mut lines = neighbours.lines().map(str::split_whitespace);
    let flags = lines.find_map(|mut line| {
        (line.next() == Some(gateway))
            .then(|| line.nth(1))
            .flatten()
    })?;
    let flags = u32::from_str_radix(flags.trim_start_matches("0x"), 16).ok()?;
    Some(flags != 0)
}

fn asked(server: SocketAddr) -> std::io::Result<bool> {
    let any = if server.is_ipv4() {
        IpAddr::from([0, 0, 0, 0])
    } else {
        Ipv6Addr::UNSPECIFIED.into()
    };
    let socket = UdpSocket::bind((any, 0))?;
    socket.connect(server)?;
    for _ in 0..TRIES {
        socket.send(&QUESTION)?;
        let end = Instant::now() + WAIT;
        while let Some(rest) = end.checked_duration_since(Instant::now()) {
            socket.set_read_timeout(Some(rest.max(Duration::from_millis(1))))?;
            let mut answer = [0; 512];
            match socket.recv(&mut answer) {
                Ok(length) if length > 2 => {
                    if answer[..2] == QUESTION[..2] && answer[2] & ANSWER != 0 {
                        return Ok(true);
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }
    Ok(false)
}

fn answers(server: &str) -> Option<bool> {
    let server: IpAddr = server.parse().ok()?;
    let is_local = matches!(server, IpAddr::V6(server) if server.is_unicast_link_local());
    if is_local {
        return None;
    }
    Some(asked((server, DNS).into()).unwrap_or(false))
}

pub fn look(found: &mut Found) {
    let neighbours = std::fs::read_to_string(NEIGHBOURS).unwrap_or_default();
    for card in found
        .cards
        .iter_mut()
        .filter(|card| card.state == CONNECTED)
    {
        let gateway = card.gateways.first();
        card.has_gateway = gateway.and_then(|gateway| is_near(&neighbours, gateway));
        card.has_dns = card.servers.first().and_then(|server| answers(server));
    }
}

fn first(card: &Card, is_used: bool) -> Step {
    let speed = (card.speed > 0).then(|| format!("{} Mbit/s", card.speed));
    if card.kind == Kind::Wifi {
        return if is_used {
            let words = speed.unwrap_or_else(|| "Connected".into());
            Step::new("Wi-Fi", words, Health::Good)
        } else {
            Step::new("Wi-Fi", NOTHING, Health::Unknown)
        };
    }
    if card.has_cable {
        let words = speed.unwrap_or_else(|| "Plugged in".into());
        Step::new("Cable", words, Health::Good)
    } else {
        Step::new("Cable", "No cable", Health::Bad)
    }
}

fn server(label: &str, address: Option<&String>, answers: Option<bool>) -> Step {
    match (address, answers) {
        (None, _) => Step::new(label, NOTHING, Health::Unknown),
        (Some(_), Some(false)) => Step::new(label, "No answer", Health::Bad),
        (Some(address), Some(true)) => Step::new(label, address.as_str(), Health::Good),
        (Some(address), None) => Step::new(label, address.as_str(), Health::Unknown),
    }
}

pub fn steps(card: Option<&Card>, is_used: bool) -> Vec<Step> {
    let nothing = |label| Step::new(label, NOTHING, Health::Unknown);
    let start = card.map_or_else(|| nothing("Cable"), |card| first(card, is_used));
    let Some(card) = card.filter(|_| is_used) else {
        return vec![
            start,
            nothing("Gateway"),
            nothing("DNS"),
            nothing("Internet"),
        ];
    };
    let through = (card.internet == INTERNET).then_some(true);
    let (words, health) = match card.internet {
        INTERNET => ("Reachable", Health::Good),
        LIMITED => ("Limited", Health::Bad),
        LOGIN => ("Needs a login", Health::Bad),
        NO_INTERNET => ("Not reachable", Health::Bad),
        _ => ("Not checked", Health::Unknown),
    };
    vec![
        start,
        server(
            "Gateway",
            card.gateways.first(),
            through.or(card.has_gateway),
        ),
        server("DNS", card.servers.first(), card.has_dns),
        Step::new("Internet", words, health),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gateway_is_known_from_the_list_of_neighbours() {
        let text = "IP address       HW type     Flags       HW address            Mask     Device\n\
            10.1.0.1         0x1         0x2         00:11:22:33:44:55     *        enp9s0\n\
            10.1.0.9         0x1         0x0         00:00:00:00:00:00     *        enp9s0\n";
        assert_eq!(is_near(text, "10.1.0.1"), Some(true));
        assert_eq!(is_near(text, "10.1.0.9"), Some(false));
        assert_eq!(is_near(text, "10.1.0.2"), None);
    }

    #[test]
    fn a_dns_server_that_answers_is_told_from_one_that_does_not() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let answering = std::thread::spawn(move || {
            let mut question = [0; 512];
            let (length, from) = server.recv_from(&mut question).unwrap();
            server.send_to(b"no", from).unwrap();
            question[2] |= ANSWER;
            server.send_to(&question[..length], from).unwrap();
            server
        });
        assert!(asked(address).unwrap());
        let silent = answering.join().unwrap();
        assert!(!asked(silent.local_addr().unwrap()).unwrap());
        assert_eq!(answers("fe80::1"), None);
        assert_eq!(answers("nothing"), None);
    }

    #[test]
    fn the_way_shows_where_it_ends() {
        let mut card = Card {
            state: CONNECTED,
            has_cable: true,
            speed: 1000,
            gateways: vec!["10.0.0.1".into()],
            servers: vec!["10.0.0.2".into()],
            internet: INTERNET,
            has_dns: Some(true),
            ..Card::default()
        };
        let shown = |card: &Card, is_used| -> Vec<(String, Health)> {
            let steps = steps(Some(card), is_used).into_iter();
            steps.map(|step| (step.value, step.state)).collect()
        };
        let (good, bad, unknown) = (Health::Good, Health::Bad, Health::Unknown);
        let wanted = [
            ("1000 Mbit/s".into(), good),
            ("10.0.0.1".into(), good),
            ("10.0.0.2".into(), good),
            ("Reachable".into(), good),
        ];
        assert_eq!(shown(&card, true), wanted);
        (card.internet, card.has_dns, card.has_gateway) = (NO_INTERNET, Some(false), Some(true));
        let broken = shown(&card, true);
        assert_eq!(broken[1].1, good);
        assert_eq!(broken[2], ("No answer".into(), bad));
        assert_eq!(broken[3], ("Not reachable".into(), bad));
        card.internet = 0;
        assert_eq!(shown(&card, true)[3], ("Not checked".into(), unknown));
        card.has_cable = false;
        let off = shown(&card, false);
        assert_eq!(off[0], ("No cable".into(), bad));
        assert!(off[1..].iter().all(|step| step.1 == unknown));
        assert_eq!(steps(None, false).len(), 4);
    }
}
