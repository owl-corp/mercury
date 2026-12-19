use serenity::all::{ChannelId, ChannelType};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, RwLock};

/// Fields of a guild channel that the message handler needs.
#[derive(Clone, Copy, Debug)]
pub struct ChannelInfo {
    pub kind: ChannelType,
    pub parent_id: Option<ChannelId>,
}

impl ChannelInfo {
    pub fn is_thread(&self) -> bool {
        is_thread_kind(self.kind)
    }
}

pub fn is_thread_kind(kind: ChannelType) -> bool {
    matches!(
        kind,
        ChannelType::NewsThread | ChannelType::PublicThread | ChannelType::PrivateThread
    )
}

/// In-memory copy of the channel layout. Serenity has no cache feature enabled,
/// so this map replaces one HTTP request per message.
///
/// Thread entries exist only for threads that the database already holds.
#[derive(Default)]
pub struct ChannelCache {
    inner: RwLock<HashMap<ChannelId, ChannelInfo>>,
}

impl ChannelCache {
    pub fn get(&self, id: ChannelId) -> Option<ChannelInfo> {
        self.inner.read().unwrap().get(&id).copied()
    }

    pub fn insert(&self, id: ChannelId, info: ChannelInfo) {
        self.inner.write().unwrap().insert(id, info);
    }

    pub fn remove(&self, id: ChannelId) {
        self.inner.write().unwrap().remove(&id);
    }

    pub fn replace(&self, map: HashMap<ChannelId, ChannelInfo>) {
        *self.inner.write().unwrap() = map;
    }
}

/// Set of user IDs that exist in the database.
///
/// The bot never deletes user rows, so a positive entry stays valid.
/// The set resets when it reaches its limit, which bounds memory use.
pub struct KnownUsers {
    inner: Mutex<HashSet<u64>>,
}

const KNOWN_USERS_LIMIT: usize = 50_000;

impl Default for KnownUsers {
    fn default() -> Self {
        Self { inner: Mutex::new(HashSet::new()) }
    }
}

impl KnownUsers {
    pub fn contains(&self, id: u64) -> bool {
        self.inner.lock().unwrap().contains(&id)
    }

    pub fn insert(&self, id: u64) {
        let mut set = self.inner.lock().unwrap();
        if set.len() >= KNOWN_USERS_LIMIT {
            set.clear();
        }
        set.insert(id);
    }
}
