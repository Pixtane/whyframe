//! whyframe turns a short text script into a math explainer video.
//!
//! ```no_run
//! let script = whyframe::script::parse("> Look.\n  plot P x=-3..3 y=-1..9\n  curve f x^2").unwrap();
//! let scene = whyframe::scene::build(&script, None).unwrap();
//! let opts = whyframe::video::Opts { height: 1080, fps: 30, crf: 18 };
//! whyframe::video::render(&scene, std::path::Path::new("out.mp4"), None, &opts).unwrap();
//! ```
pub mod check;
pub mod draw;
pub mod expr;
pub mod scene;
pub mod script;
pub mod r#type;
pub mod video;
