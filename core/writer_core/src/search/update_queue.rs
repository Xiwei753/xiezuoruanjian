use std::collections::VecDeque;

use super::types::SearchIndexUpdate;

pub struct SearchUpdateQueue {
    queue: VecDeque<SearchIndexUpdate>,
    pending_object_ids: std::collections::HashSet<String>,
}

impl SearchUpdateQueue {
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            pending_object_ids: std::collections::HashSet::new(),
        }
    }

    /// 同一批内同一个对象只保留最后一条动作，删除也占用原队列位置。
    pub fn enqueue(&mut self, update: SearchIndexUpdate) {
        if self.pending_object_ids.insert(update.object_id.clone()) {
            self.queue.push_back(update);
        } else if let Some(existing) = self
            .queue
            .iter_mut()
            .find(|u| u.object_id == update.object_id)
        {
            *existing = update;
        }
    }

    pub fn drain(&mut self) -> Vec<SearchIndexUpdate> {
        self.pending_object_ids.clear();
        self.queue.drain(..).collect()
    }

    pub fn clear(&mut self) {
        self.pending_object_ids.clear();
        self.queue.clear();
    }

    pub fn clear_by_project_id(&mut self, project_id: &str) {
        let keep: Vec<SearchIndexUpdate> = self
            .queue
            .drain(..)
            .filter(|u| u.target.as_ref().and_then(|t| t.project_id.as_deref()) != Some(project_id))
            .collect();
        self.queue = keep.into_iter().collect();
        self.pending_object_ids = self.queue.iter().map(|u| u.object_id.clone()).collect();
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

impl Default for SearchUpdateQueue {
    fn default() -> Self {
        Self::new()
    }
}
