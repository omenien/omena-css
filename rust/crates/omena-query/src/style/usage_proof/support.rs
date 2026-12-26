//! In this language a firing is a read, or one fact AND one composition
//! occurrence. Therefore a minimum support is a shortest grounded path.
//! A path with a repeated vertex cannot improve it. Never apply this argument
//! to rules with two independently derived inputs.
use super::{BTreeMap, BTreeSet, Class, Component, Premise};
use std::collections::VecDeque;

pub(super) fn summarize(
    query: &Class,
    premises: &[Premise],
) -> (Vec<Component>, Option<Vec<usize>>) {
    let mut outgoing = BTreeMap::<&Class, Vec<usize>>::new();
    let mut incoming = BTreeMap::<&Class, Vec<usize>>::new();
    let mut parent = BTreeMap::new();
    let mut queue = VecDeque::new();
    let mut vertices = BTreeSet::new();
    for (i, p) in premises.iter().enumerate() {
        vertices.insert(&p.conclusion);
        if let Some(input) = &p.input {
            vertices.insert(input);
            outgoing.entry(input).or_default().push(i);
            incoming.entry(&p.conclusion).or_default().push(i);
        } else if let std::collections::btree_map::Entry::Vacant(e) = parent.entry(&p.conclusion) {
            e.insert(i);
            queue.push_back(&p.conclusion);
        }
    }
    while let Some(v) = queue.pop_front() {
        for &i in outgoing.get(v).into_iter().flatten() {
            let p = &premises[i];
            if p.applied
                && let std::collections::btree_map::Entry::Vacant(e) = parent.entry(&p.conclusion)
            {
                e.insert(i);
                queue.push_back(&p.conclusion);
            }
        }
    }
    let witness = parent.get(query).map(|&last| {
        let mut path = vec![last];
        let mut at = last;
        while let Some(input) = &premises[at].input {
            at = parent[input];
            path.push(at);
        }
        path.reverse();
        path
    });
    // Iterative Kosaraju over the captured occurrence set, including rules
    // that never fired. No recursive expansion of cyclic explanations.
    let mut visited = BTreeSet::new();
    let mut order = Vec::new();
    for v in vertices {
        let mut stack = vec![(v, false)];
        while let Some((current, exiting)) = stack.pop() {
            if exiting {
                order.push(current);
                continue;
            }
            if visited.insert(current) {
                stack.push((current, true));
                for &next in outgoing.get(current).into_iter().flatten() {
                    stack.push((&premises[next].conclusion, false));
                }
            }
        }
    }
    let mut components = Vec::new();
    while let Some(v) = order.pop() {
        if !visited.remove(v) {
            continue;
        }
        let mut group = BTreeSet::from([v]);
        let mut stack = vec![v];
        while let Some(current) = stack.pop() {
            for &i in incoming.get(current).into_iter().flatten() {
                if let Some(pred) = premises[i].input.as_ref()
                    && visited.remove(pred)
                {
                    group.insert(pred);
                    stack.push(pred);
                }
            }
        }
        if group.len() == 1
            && !outgoing
                .get(v)
                .into_iter()
                .flatten()
                .any(|&i| &premises[i].conclusion == v)
        {
            continue;
        }
        let mut steps = Vec::new();
        let mut seeds = Vec::new();
        for (i, p) in premises
            .iter()
            .enumerate()
            .filter(|(_, p)| group.contains(&p.conclusion))
        {
            if p.input.as_ref().is_some_and(|input| group.contains(input)) {
                steps.push(i);
            } else if p.applied {
                seeds.push(i);
            }
        }
        components.push(Component {
            members: group.into_iter().cloned().collect(),
            grounded: !seeds.is_empty(),
            seeds,
            steps,
        });
    }
    (components, witness)
}
