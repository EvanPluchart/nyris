//! Vue d'un terminal du démon : rendu mince, sans émulateur (le démon émule, l'app affiche).

#![allow(dead_code)] // J2b, retiré à la Task 12

pub mod clipboard;
pub mod element;
pub mod input_queue;
pub mod keys;
pub mod link;
pub mod metrics;
pub mod model;
pub mod mouse;
pub mod selection;
pub mod theme;
pub mod view;
