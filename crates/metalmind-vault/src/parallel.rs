use std::num::NonZeroUsize;
use std::thread;

/// `work` sobre cada elemento, repartido en un hilo por núcleo, con los
/// resultados en el orden de `items`.
pub(crate) fn in_parallel<T: Send, R: Send>(items: Vec<T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let threads = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let chunk = items.len().div_ceil(threads).max(1);
    let mut chunks = Vec::new();
    let mut items = items.into_iter();
    loop {
        let part: Vec<T> = items.by_ref().take(chunk).collect();
        if part.is_empty() {
            break;
        }
        chunks.push(part);
    }
    let work = &work;
    thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|part| scope.spawn(move || part.into_iter().map(work).collect::<Vec<R>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

/// Lo que dan `left` y `right`, corridas a la vez.
pub(crate) fn join<L: Send, R>(
    left: impl FnOnce() -> L + Send,
    right: impl FnOnce() -> R,
) -> (L, R) {
    thread::scope(|scope| {
        let left = scope.spawn(left);
        let right = right();
        let left = left
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        (left, right)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conserva_el_orden() {
        let items: Vec<usize> = (0..500).collect();
        assert_eq!(in_parallel(items.clone(), |item| item), items);
    }

    #[test]
    fn da_los_dos_resultados() {
        let words = ["a", "b"];
        assert_eq!(
            join(|| words.concat(), || words.len()),
            ("ab".to_owned(), 2)
        );
    }

    #[test]
    #[should_panic(expected = "se propaga")]
    fn el_panico_del_otro_hilo_se_propaga() {
        join(|| panic!("se propaga"), || ());
    }
}
