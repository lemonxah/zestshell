use super::network::{Active, Saved};
use zestshell_common::tr;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Off,
    Connecting,
    On,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vpn {
    pub path: String,
    pub name: String,
    pub link: Link,
    pub was_last: bool,
}

pub fn is_vpn(kind: &str) -> bool {
    matches!(kind, "vpn" | "wireguard")
}

pub fn list(saved: &[Saved], active: &[Active], is_wanted: fn(&str) -> bool) -> Vec<Vpn> {
    let link = |path: &str| {
        let links = active.iter().filter(|active| active.profile == path);
        links
            .map(|active| match active.state {
                1 => Link::Connecting,
                2 => Link::On,
                _ => Link::Off,
            })
            .max_by_key(|link| *link as u8)
            .unwrap_or_default()
    };
    let known = || saved.iter().filter(|saved| is_wanted(&saved.kind));
    let last = known()
        .map(|saved| saved.used)
        .max()
        .filter(|used| *used > 0);
    let mut vpns: Vec<Vpn> = known()
        .map(|saved| Vpn {
            path: saved.path.to_string(),
            name: saved.name.clone(),
            link: link(saved.path.as_str()),
            was_last: Some(saved.used) == last,
        })
        .collect();
    vpns.sort_by(|one, other| {
        let key = |vpn: &Vpn| (vpn.name.to_lowercase(), vpn.path.clone());
        key(one).cmp(&key(other))
    });
    vpns
}

pub fn next(vpns: &[Vpn]) -> Option<&Vpn> {
    vpns.iter().find(|vpn| vpn.was_last).or(vpns.first())
}

pub fn active(vpns: &[Vpn]) -> impl Iterator<Item = &Vpn> {
    vpns.iter().filter(|vpn| vpn.link != Link::Off)
}

pub fn words(vpns: &[Vpn]) -> String {
    let on: Vec<&Vpn> = active(vpns).collect();
    match on.as_slice() {
        [] => tr!("Off").into(),
        on if on.iter().any(|vpn| vpn.link == Link::Connecting) => tr!("Connecting").into(),
        [one] => one.name.clone(),
        on => tr!("{} connected", on.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::network::{Settings, saved};
    use super::*;
    use std::collections::HashMap;
    use zbus::{OwnedObjectPath, Variant};

    fn profile(at: u32, kind: &str, name: &str, used: Option<u64>) -> Saved {
        let mut connection = HashMap::new();
        let mut put = |key: &str, value: Variant<'_>| {
            connection.insert(key.to_owned(), value.try_to_owned().unwrap());
        };
        put("type", kind.into());
        put("id", name.into());
        if let Some(used) = used {
            put("timestamp", used.into());
        }
        let settings = Settings::from([("connection".to_owned(), connection)]);
        let path = OwnedObjectPath::try_from(format!("/{at}")).unwrap();
        saved(path, &settings).unwrap()
    }

    fn active_at(profile: &str, state: u32) -> Active {
        Active {
            path: OwnedObjectPath::try_from("/active").unwrap(),
            profile: profile.into(),
            state,
        }
    }

    #[test]
    fn saved_vpns_are_read_with_their_state() {
        let saved = [
            profile(1, "802-3-ethernet", "Wired", Some(90)),
            profile(2, "wireguard", "home", Some(20)),
            profile(3, "vpn", "Work", Some(50)),
            profile(4, "vpn", "Another", None),
        ];
        let vpns = list(&saved, &[], is_vpn);
        let names: Vec<&str> = vpns.iter().map(|vpn| vpn.name.as_str()).collect();
        assert_eq!(names, ["Another", "home", "Work"]);
        assert!(vpns.iter().all(|vpn| vpn.link == Link::Off));
        assert_eq!(next(&vpns).unwrap().path, "/3");
        assert_eq!(words(&vpns), "Off");
        let vpns = list(&saved, &[active_at("/3", 1), active_at("/1", 2)], is_vpn);
        assert_eq!(words(&vpns), "Connecting");
        assert_eq!(active(&vpns).count(), 1);
        let vpns = list(&saved, &[active_at("/3", 2)], is_vpn);
        assert_eq!(words(&vpns), "Work");
        let vpns = list(&saved, &[active_at("/3", 4), active_at("/3", 2)], is_vpn);
        assert_eq!(words(&vpns), "Work");
        let vpns = list(&saved, &[active_at("/3", 2), active_at("/2", 2)], is_vpn);
        assert_eq!(words(&vpns), "2 connected");
        assert_eq!(words(&list(&saved, &[active_at("/3", 3)], is_vpn)), "Off");
    }

    #[test]
    fn a_vpn_that_was_never_used_is_the_first_of_the_list() {
        let saved = [
            profile(1, "vpn", "b", None),
            profile(2, "vpn", "a", Some(0)),
        ];
        assert_eq!(next(&list(&saved, &[], is_vpn)).unwrap().name, "a");
        assert_eq!(next(&list(&saved[..0], &[], is_vpn)), None);
        let unnamed = Settings::from([("connection".to_owned(), HashMap::new())]);
        let path = OwnedObjectPath::try_from("/9").unwrap();
        assert!(super::super::network::saved(path, &unnamed).is_none());
    }
}
