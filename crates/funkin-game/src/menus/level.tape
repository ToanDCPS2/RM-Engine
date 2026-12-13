// RM Engine's `Level` class, which level scripts extend (story mode weeks).
// Conditions work as in Haxe here: `none`, `false` and 0 count as false.
//! haxe-conditions


class Level {
    let mut id;
    let mut _data = none;

    fn new(&mut self, mut id, mut params) {
        self.id = id;
    }

    fn getSongs(&mut self) {
        return self._data.songs;
    }

    fn getTitle(&mut self) {
        return self._data.title;
    }

    fn getSongDisplayNames(&mut self, mut difficulty) {
        return self._data.names;
    }

    fn isUnlocked(&mut self) {
        return true;
    }

    fn isVisible(&mut self) {
        return self._data.visible;
    }

    fn getDifficulties(&mut self) {
        return self._data.difficulties;
    }

    fn toString(&mut self) {
        return (("Level(" + self.id) + ")");
    }
}

