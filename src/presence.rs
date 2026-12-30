//! Optional in-memory projection. No provider, credentials or network in this build.
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Friend {
    pub name: String,
    pub avatar: Option<Vec<u8>>,
    pub game: String,
}

pub struct Snapshot {
    pub provider: String,
    pub account: String,
    pub observed: i64,
    pub expires: i64,
    pub friends: Vec<Friend>,
}

#[derive(Default)]
pub struct Presence {
    generation: u64,
    scope: Option<(String, String)>,
    by_game: HashMap<String, Vec<Friend>>,
    expires: i64,
}
pub struct Activity<'a> {
    pub matches: &'a [Friend],
    pub others: Vec<&'a Friend>,
}

impl Presence {
    pub fn disconnect(&mut self) {
        self.generation += 1;
        self.scope = None;
        self.by_game.clear();
        self.expires = 0;
    }
    pub fn request(&mut self, provider: String, account: String) -> u64 {
        self.disconnect();
        self.scope = Some((provider, account));
        self.generation
    }
    pub fn accept(&mut self, generation: u64, response: Option<Snapshot>, now: i64) {
        if generation != self.generation {
            return;
        }
        self.generation += 1;
        self.by_game.clear();
        let Some(snapshot) = response else { return };
        if self.scope.as_ref() != Some(&(snapshot.provider, snapshot.account))
            || snapshot.observed > now
            || snapshot.expires <= now
        {
            return;
        }
        self.expires = snapshot.expires;
        for friend in snapshot.friends.into_iter().filter(|f| !f.game.is_empty()) {
            self.by_game
                .entry(friend.game.clone())
                .or_default()
                .push(friend);
        }
    }
    pub fn activity(&self, provider: &str, game: &str, now: i64) -> Option<Activity<'_>> {
        if now >= self.expires || self.scope.as_ref()?.0 != provider {
            return None;
        }
        let matches = self.by_game.get(game)?;
        let mut others: Vec<_> = self
            .by_game
            .iter()
            .filter(|(k, _)| *k != game)
            .flat_map(|(_, fs)| fs)
            .collect();
        others.sort_by_key(|friend| &friend.name);
        Some(Activity { matches, others })
    }
}

#[test]
fn soc_01_expiry_denial_and_out_of_order() {
    let mut p = Presence::default();
    let sample = || Snapshot {
        provider: "Steam".into(),
        account: "A".into(),
        observed: 1,
        expires: 5,
        friends: ["10", "10", "4", "8"]
            .map(|id| Friend {
                name: "Sam".into(),
                avatar: Some(vec![0]),
                game: id.into(),
            })
            .into(),
    };
    let g = p.request("Steam".into(), "A".into());
    p.accept(g, Some(sample()), 2);
    let a = p.activity("Steam", "10", 3).unwrap();
    assert_eq!((a.matches.len(), a.others.len()), (2, 2));
    assert!(p.activity("Steam", "10", 5).is_none());
    assert!(p.activity("Heroic", "10", 2).is_none());
    assert!(p.activity("Steam", "20", 2).is_none());
    let g = p.request("Steam".into(), "A".into());
    let newer = p.request("Steam".into(), "B".into());
    p.accept(newer, None, 3);
    p.accept(g, Some(sample()), 4);
    assert!(p.activity("Steam", "4", 4).is_none());
    p.disconnect();
    assert!(p.by_game.is_empty());
}
