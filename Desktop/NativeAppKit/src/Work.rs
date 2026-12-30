//! Cancellation and bounded latest-value publication. No polling or UI ownership.
use std::{
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};
#[derive(Default)]
struct Shared {
    Epoch: Mutex<u64>,
    Wake: Condvar,
}
#[derive(Default)]
pub struct Cancellation {
    Shared: Arc<Shared>,
}
#[derive(Clone)]
pub struct JobToken {
    Shared: Arc<Shared>,
    Epoch: u64,
}
impl Cancellation {
    pub fn Token(&self) -> JobToken {
        JobToken {
            Shared: self.Shared.clone(),
            Epoch: *self.Shared.Epoch.lock().unwrap_or_else(|P| P.into_inner()),
        }
    }
    pub fn Cancel(&self) {
        let mut E = self.Shared.Epoch.lock().unwrap_or_else(|P| P.into_inner());
        *E = E.wrapping_add(1);
        self.Shared.Wake.notify_all();
    }
}
impl Drop for Cancellation {
    fn drop(&mut self) {
        self.Cancel();
    }
}
impl JobToken {
    pub fn Current(&self) -> bool {
        *self.Shared.Epoch.lock().unwrap_or_else(|P| P.into_inner()) == self.Epoch
    }
    /// True after the duration, false on cancellation. Cancellation never waits
    /// for an input/IO callback because the token lock is not held during work.
    pub fn Wait(&self, Delay: Duration) -> bool {
        let E = self.Shared.Epoch.lock().unwrap_or_else(|P| P.into_inner());
        let (E, _) = self
            .Shared
            .Wake
            .wait_timeout_while(E, Delay, |E| *E == self.Epoch)
            .unwrap_or_else(|P| P.into_inner());
        *E == self.Epoch
    }
}
pub struct Latest<T> {
    Value: Mutex<Option<Arc<T>>>,
}
impl<T> Default for Latest<T> {
    fn default() -> Self {
        Self {
            Value: Mutex::new(None),
        }
    }
}
impl<T> Latest<T> {
    pub fn Publish(&self, Value: T) {
        *self.Value.lock().unwrap_or_else(|P| P.into_inner()) = Some(Arc::new(Value));
    }
    pub fn Take(&self) -> Option<Arc<T>> {
        self.Value.lock().unwrap_or_else(|P| P.into_inner()).take()
    }
}
#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn CancellationWakesWaitsAndOldJobsCannotResume() {
        let Source = Cancellation::default();
        let Old = Source.Token();
        let WorkerToken = Old.clone();
        let Worker = std::thread::spawn(move || WorkerToken.Wait(Duration::from_secs(60)));
        Source.Cancel();
        assert!(!Worker.join().unwrap());
        assert!(!Old.Current());
        let New = Source.Token();
        assert!(New.Current());
        assert!(!Old.Current());
        drop(Source);
        assert!(!New.Current());
    }
    #[test]
    fn LatestPublicationDropsSupersededValuesButRetainedSnapshotsStayValid() {
        let Mail = Latest::default();
        Mail.Publish(vec![1]);
        let Retained = Mail.Take().unwrap();
        for I in 0..10000 {
            Mail.Publish(vec![I]);
        }
        assert_eq!(**Retained, vec![1]);
        assert_eq!(*Mail.Take().unwrap(), vec![9999]);
        assert!(Mail.Take().is_none());
    }
}
