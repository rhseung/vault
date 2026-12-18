use serde::{Deserialize, Serialize};

// 필드 순서가 곧 비교 순서다: 물리 시각, 카운터, 기기 ID. 같은 시각이면 기기 ID로 모든 기기가 같은 승자를 고른다.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Hlc {
    #[serde(rename = "t")]
    pub ms: u64,
    #[serde(rename = "c")]
    pub counter: u32,
    #[serde(rename = "d")]
    pub device: String,
}

impl Hlc {
    pub fn new(ms: u64, counter: u32, device: impl Into<String>) -> Self {
        Self {
            ms,
            counter,
            device: device.into(),
        }
    }
}

// base는 이 값을 쓸 때 기기가 보고 있던 값의 시각이다. 두 쓰기가 서로를 보지 못했으면 진짜 동시 수정이다.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Stamp {
    pub at: Hlc,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<Hlc>,
}

impl Stamp {
    pub fn saw(&self, other: &Self) -> bool {
        self.base.as_ref().is_some_and(|base| *base >= other.at)
    }

    pub fn concurrent(&self, other: &Self) -> bool {
        self.at != other.at && !self.saw(other) && !other.saw(self)
    }
}

#[derive(Debug, Clone)]
pub struct Clock {
    last: Hlc,
}

impl Clock {
    pub fn new(device: impl Into<String>) -> Self {
        Self {
            last: Hlc::new(0, 0, device),
        }
    }

    pub fn device(&self) -> &str {
        &self.last.device
    }

    // 기기 시계가 뒤로 가도 시각을 물리지 않고 카운터를 올린다.
    pub fn tick(&mut self, physical_ms: u64) -> Hlc {
        if physical_ms > self.last.ms {
            self.last.ms = physical_ms;
            self.last.counter = 0;
        } else {
            self.last.counter = self.last.counter.saturating_add(1);
        }
        self.last.clone()
    }

    pub fn observe(&mut self, remote: &Hlc) {
        if remote.ms > self.last.ms {
            self.last.ms = remote.ms;
            self.last.counter = remote.counter;
        } else if remote.ms == self.last.ms {
            self.last.counter = self.last.counter.max(remote.counter);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, Hlc, Stamp};

    #[test]
    fn ticks_stay_ordered_when_the_wall_clock_goes_back() {
        let mut clock = Clock::new("mac");
        let first = clock.tick(1_000);
        let second = clock.tick(900);
        let third = clock.tick(1_000);
        assert!(first < second && second < third);
        assert_eq!(third, Hlc::new(1_000, 2, "mac"));
    }

    #[test]
    fn observing_a_later_clock_moves_ahead_of_it() {
        let mut clock = Clock::new("mac");
        clock.tick(1_000);
        let remote = Hlc::new(5_000, 3, "phone");
        clock.observe(&remote);
        assert!(clock.tick(1_200) > remote);
    }

    #[test]
    fn device_breaks_ties() {
        assert!(Hlc::new(1, 0, "a") < Hlc::new(1, 0, "b"));
        assert!(Hlc::new(1, 9, "a") < Hlc::new(2, 0, "a"));
    }

    #[test]
    fn writes_from_the_same_base_are_concurrent() {
        let base = Hlc::new(1, 0, "mac");
        let mac = Stamp {
            at: Hlc::new(5, 0, "mac"),
            base: Some(base.clone()),
        };
        let phone = Stamp {
            at: Hlc::new(6, 0, "phone"),
            base: Some(base),
        };
        assert!(mac.concurrent(&phone));
        let later = Stamp {
            at: Hlc::new(7, 0, "mac"),
            base: Some(phone.at.clone()),
        };
        assert!(!later.concurrent(&phone));
    }
}
