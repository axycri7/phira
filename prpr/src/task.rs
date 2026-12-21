//! Time consuming task management.

use std::{
    future::Future,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
};

pub struct Task<T: Send + 'static>(Arc<(AtomicBool, Mutex<Option<T>>)>);

impl<T: Send + 'static> Clone for Task<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Send + 'static> Task<T> {
    pub fn new(future: impl Future<Output = T> + Send + 'static) -> Self {
        let arc = Arc::new((AtomicBool::new(false), Mutex::new(None)));
        {
            let arc = Arc::clone(&arc);
            tokio::spawn(async move {
                let result = future.await;
                *arc.1.lock().unwrap() = Some(result);
                arc.0.store(true, Ordering::Release);
            });
        }
        Self(arc)
    }

    pub fn pending() -> Self {
        Self::new(std::future::pending())
    }

    pub fn ok(&self) -> bool {
        self.0 .0.load(Ordering::Acquire)
    }

    pub fn take(&mut self) -> Option<T> {
        if !self.0 .0.load(Ordering::Acquire) {
            return None;
        }
        let res = self.0 .1.lock().unwrap().take();
        if res.is_some() {
            self.0 .0.store(false, Ordering::Release);
        }
        res
    }

    pub fn get(&self) -> MutexGuard<'_, Option<T>> {
        self.0 .1.lock().unwrap()
    }
}

impl<T: Send + Clone + 'static> Task<T> {
    pub fn clone_result(&self) -> Option<T> {
        if !self.0 .0.load(Ordering::Acquire) {
            return None;
        }
        self.0 .1.lock().unwrap().clone()
    }
}
