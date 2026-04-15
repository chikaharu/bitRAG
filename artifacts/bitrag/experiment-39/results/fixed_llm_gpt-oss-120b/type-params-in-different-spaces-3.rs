trait Tr: Sized {
    fn test<X>(u: X) -> Self
    where
        X: Into<Self>,
    {
        u.into()
    }
}

fn main() {}