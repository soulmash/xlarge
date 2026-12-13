//! The community binary. It runs the server with no enterprise module.
//! An enterprise build calls the same entry with its own modules (spec 097).

// Spec 151, 2026-11-09: two allocators measured against the system one. Each
// is a feature, so the default binary is unchanged and the tree carries no
// allocator at runtime unless a measurement asks for one.
#[cfg(all(feature = "mimalloc", feature = "snmalloc"))]
compile_error!("a binary has one global allocator: pick mimalloc or snmalloc");

#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(feature = "snmalloc")]
#[global_allocator]
static ALLOCATOR: snmalloc_rs::SnMalloc = snmalloc_rs::SnMalloc;

fn main() -> std::process::ExitCode {
    xlarge::serve_with(&[])
}
