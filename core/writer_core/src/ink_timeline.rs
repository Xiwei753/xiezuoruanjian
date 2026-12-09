//! Shared chronological lookup for ink samples encoded as [x, y, ms, radius].

pub(crate) fn prefix_len<T: Copy + PartialOrd>(points: &[[T; 4]], time: T) -> usize {
    points.partition_point(|point| point[2] <= time)
}
