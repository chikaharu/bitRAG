use std::fmt::Debug;

/// Extension trait for `usize`.
trait UsizeExt {
    /// Returns `true` if the number is even.
    fn is_even(self) -> bool;

    /// Returns a tuple containing the number twice.
    fn duplicate(self) -> (usize, usize);
}

impl UsizeExt for usize {
    fn is_even(self) -> bool {
        self % 2 == 0
    }

    fn duplicate(self) -> (usize, usize) {
        (self, self)
    }
}

/// Extension trait for string slices (`&str`).
trait StrExt {
    /// Returns the first character of the string, if any.
    fn first_char(&self) -> Option<char>;

    /// Repeats the string `n` times and returns the resulting `String`.
    fn repeat_str(&self, n: usize) -> String;
}

impl StrExt for str {
    fn first_char(&self) -> Option<char> {
        self.chars().next()
    }

    fn repeat_str(&self, n: usize) -> String {
        self.repeat(n)
    }
}

fn main() {
    // Demonstrate `UsizeExt`
    let value: usize = 42;
    println!("Is {} even? {}", value, value.is_even());
    println!("Duplicate of {}: {:?}", value, value.duplicate());

    // Demonstrate `StrExt`
    let text: &str = "rust";
    println!("First character of \"{}\": {:?}", text, text.first_char());
    println!("\"{}\" repeated 3 times: {}", text, text.repeat_str(3));
}