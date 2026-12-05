pub trait Overlay: Sized {
    fn overlay(self, top: Self) -> Self;
}
