//! Kotlin's random number generator, so that a seed gives the same tune as in the Android app.

pub struct Random {
    x: i32,
    y: i32,
    z: i32,
    w: i32,
    v: i32,
    add: i32,
}
impl Random {
    pub fn new(seed: i32) -> Random {
        let hi = seed >> 31;
        let mut r = Random { x: seed, y: hi, z: 0, w: 0, v: !seed, add: (seed << 10) ^ ((hi as u32 >> 4) as i32) };
        for _ in 0..64 {
            r.next();
        }
        r
    }
    /// A generator that is different every time.
    pub fn fresh() -> Random {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        Random::new((t ^ (t >> 32)) as i32)
    }
    fn next(&mut self) -> i32 {
        let mut t = self.x;
        t ^= (t as u32 >> 2) as i32;
        (self.x, self.y, self.z) = (self.y, self.z, self.w);
        let v = self.v;
        self.w = v;
        t = (t ^ (t << 1)) ^ v ^ (v << 4);
        self.v = t;
        self.add = self.add.wrapping_add(362437);
        t.wrapping_add(self.add)
    }
    fn bits(&mut self, n: u32) -> i32 {
        (self.next() as u32 >> (32 - n)) as i32
    }
    /// 0 until `n`.
    pub fn below(&mut self, n: i32) -> i32 {
        if n & n.wrapping_neg() == n {
            return if n == 1 {
                self.next();
                0
            } else {
                self.bits(n.trailing_zeros())
            };
        }
        loop {
            let b = (self.next() as u32 >> 1) as i32;
            let v = b % n;
            if b.wrapping_sub(v).wrapping_add(n - 1) >= 0 {
                return v;
            }
        }
    }
    pub fn range(&mut self, a: i32, b: i32) -> i32 {
        a + self.below(b - a)
    }
    pub fn float(&mut self) -> f32 {
        self.bits(24) as f32 / (1 << 24) as f32
    }
    pub fn bool(&mut self) -> bool {
        self.bits(1) != 0
    }
    pub fn pick<T: Copy>(&mut self, l: &[T]) -> T {
        l[self.below(l.len() as i32) as usize]
    }
    pub fn shuffle<T>(&mut self, l: &mut [T]) {
        for i in (1..l.len()).rev() {
            l.swap(i, self.below(i as i32 + 1) as usize);
        }
    }
}
