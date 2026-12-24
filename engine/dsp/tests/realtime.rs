//! The audio callback must never allocate or free memory.

mod common;
use common::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;
use voxform_dsp::{library, preset::Kind, Chain, Cleanup, Command, LiveGraph, Play, Quality, SoundRoute};

struct Counting;
thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<usize> = const { Cell::new(0) };
}
fn note() {
    let _ = ARMED.try_with(|a| {
        if a.get() {
            COUNT.with(|c| c.set(c.get() + 1));
        }
    });
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note();
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        note();
        System.dealloc(p, l)
    }
}
#[global_allocator]
static A: Counting = Counting;

#[test]
fn processing_switching_and_playing_do_not_touch_the_heap() {
    let mut g = LiveGraph::new(SR);
    let x = speech(130.0, 0.2, SR);
    let (mut r, mut m) = (vec![0.0; 480], vec![0.0; 480]);
    let clip = Arc::new(vec![0.1f32; 2000]);
    for p in library::bundled() {
        let p = if p.kind == Kind::Timeline { p.at_age(70.0) } else { p };
        let c = Box::new(Chain::from_preset(&p, 1.0, SR, Quality::Balanced));
        let cmd = if p.kind == Kind::Soundspace { Command::Space(c) } else { Command::Voice(c) };
        let play = Command::Play(Box::new(Play { id: 1, data: clip.clone(), start: 0, end: 2000, gain: 1.0, route: SoundRoute::Voice }));
        let mut trash = Vec::with_capacity(64);
        ARMED.with(|a| a.set(true));
        g.apply(cmd);
        g.apply(play);
        g.apply(Command::Cleanup(Cleanup { denoise: 1.0, gate: true, clarity: true, ..Default::default() }));
        for b in x.chunks(480) {
            g.process(b, &mut r[..b.len()], &mut m[..b.len()]);
            let _ = g.take_meters();
            while let Some(t) = g.take_garbage() {
                trash.push(t);
            }
        }
        ARMED.with(|a| a.set(false));
        drop(trash);
        assert_eq!(COUNT.with(|c| c.replace(0)), 0, "{} allocated on the audio path", p.id);
    }
}
