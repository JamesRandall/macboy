import Foundation

/// MacBoy's Top 25: what to look out on your shelves. It's a guide, not
/// a shop: each lights up when your own copy of it is in the library.
struct Classic: Identifiable, Hashable {
    let rank: Int
    let title: String
    let year: Int
    let developer: String
    let genre: String
    let blurb: String
    /// What else it's been called: elsewhere, or by its own cartridge.
    var also: [String] = []
    /// Its other halves, which will do as well but have names of their own.
    var cousins: [String] = []
    let hue: Double
    /// Something worth knowing first.
    var note: String?
    var id: Int { rank }

    private static func plain(_ s: String) -> String { s.lowercased().replacingOccurrences(of: "&", with: "and").filter { $0.isLetter || $0.isNumber } }
    private static let byName: [String: Classic] = Dictionary(all.flatMap { c in ([c.title] + c.also + c.cousins).map { (plain($0), c) } }, uniquingKeysWith: { a, _ in a })

    /// By a file's name, or by what the cartridge calls itself.
    static func matching(title: String, header: String?) -> Classic? {
        byName[plain(title)] ?? header.flatMap { byName[plain($0)] }
    }
    /// Whether it's this one's own name, and not a cousin's.
    func isNamed(_ title: String, header: String?) -> Bool {
        let mine = Set(([self.title] + also).map(Self.plain)), theirs = Set(cousins.map(Self.plain))
        return mine.contains(Self.plain(title)) || !theirs.contains(Self.plain(title)) && header.map { mine.contains(Self.plain($0)) } ?? false
    }

    static let all: [Classic] = [
        .init(rank: 1, title: "The Legend of Zelda: Link’s Awakening", year: 1993, developer: "Nintendo", genre: "Action adventure", blurb: "A shipwreck, an island that isn’t on any map, and an egg on a mountain. It’s stranger and sadder than anybody expected of something so small.", also: ["The Legend of Zelda: Link's Awakening", "Legend of Zelda, The - Link's Awakening", "The Legend of Zelda: Link’s Awakening DX", "The Legend of Zelda: Link's Awakening DX", "Legend of Zelda, The - Link's Awakening DX", "ZELDA"], hue: 0.38, note: "The DX one from 1998 has colours, and one more dungeon that’s made of them."),
        .init(rank: 2, title: "Tetris", year: 1989, developer: "Nintendo", genre: "Puzzle", blurb: "It came in the box, and for a lot of people it never came out of the console. Music A, obviously.", also: ["Tetris (World)"], hue: 0.62),
        .init(rank: 3, title: "Pokémon Red and Blue", year: 1996, developer: "Game Freak", genre: "Role-playing", blurb: "Ten years old, out of the door, and there’s a whole world with something in every bush. It holds together by string, and it’s wonderful.", also: [], cousins: ["Pokemon - Red Version", "Pokemon - Blue Version", "Pokemon Red", "Pokemon Blue", "Pokemon Yellow", "Pokemon - Yellow Version - Special Pikachu Edition", "POKEMON RED", "POKEMON BLUE", "POKEMON YELLOW"], hue: 0.0, note: "Trading needs a second console and a cable, which MacBoy hasn’t got."),
        .init(rank: 4, title: "Super Mario Land 2: 6 Golden Coins", year: 1992, developer: "Nintendo", genre: "Platform", blurb: "Somebody’s taken his castle while he was out. Go anywhere you like to get it back: space, a turtle, or a giant clockwork Mario.", also: ["Super Mario Land 2 - 6 Golden Coins", "Super Mario Land 2", "MARIOLAND2"], hue: 0.12),
        .init(rank: 5, title: "Metroid II: Return of Samus", year: 1991, developer: "Nintendo", genre: "Exploration", blurb: "Thirty-nine to find, in the dark, and a counter in the corner going down. Then it goes up.", also: ["Metroid II - Return of Samus", "Metroid 2", "METROID2"], hue: 0.93),
        .init(rank: 6, title: "Pokémon Crystal", year: 2000, developer: "Game Freak", genre: "Role-playing", blurb: "Night falls when it’s night, and when you think you’ve finished there’s another country. The best of the old ones.", also: ["Pokemon - Crystal Version", "Pokemon Crystal", "PM_CRYSTAL"], cousins: ["Pokemon Gold", "Pokemon Silver", "Pokemon - Gold Version", "Pokemon - Silver Version", "POKEMON_GLD", "POKEMON_SLV"], hue: 0.52, note: "Its cartridge has a clock, which goes on while you’re away."),
        .init(rank: 7, title: "Donkey Kong", year: 1994, developer: "Nintendo", genre: "Puzzle platform", blurb: "It starts as the arcade game you know. Four levels later it’s finished with that, and there are ninety-seven to go.", also: ["DONKEY KONG"], hue: 0.05, note: "On a Super Game Boy it has a border, and more to hear."),
        .init(rank: 8, title: "Wario Land 3", year: 2000, developer: "Nintendo", genre: "Platform", blurb: "He can’t be killed, only flattened, frozen, set alight or turned into a snowman, and every one of those opens a door.", also: ["WARIOLAND3"], hue: 0.78),
        .init(rank: 9, title: "The Legend of Zelda: Oracle of Ages", year: 2001, developer: "Capcom", genre: "Action adventure", blurb: "The one with the thinking in it. There’s another with the fighting, and each has a secret for the other.", also: ["Legend of Zelda, The - Oracle of Ages", "Oracle of Ages", "ZELDA NAYRU"], cousins: ["The Legend of Zelda: Oracle of Seasons", "Legend of Zelda, The - Oracle of Seasons", "ZELDA DIN"], hue: 0.58, note: "Oracle of Seasons is the other. The passwords are how they talk."),
        .init(rank: 10, title: "Kirby’s Dream Land 2", year: 1995, developer: "HAL Laboratory", genre: "Platform", blurb: "A hamster, an owl and a fish, and all of them do something different with whatever he’s swallowed.", also: ["Kirby's Dream Land 2", "KIRBY2"], hue: 0.94),
        .init(rank: 11, title: "Wario Land: Super Mario Land 3", year: 1994, developer: "Nintendo", genre: "Platform", blurb: "He took over the series, and he’s only in it for the money. How big’s the house at the end? That’s up to you.", also: ["Wario Land - Super Mario Land 3", "Super Mario Land 3", "SUPERMARIOLAND3"], hue: 0.15),
        .init(rank: 12, title: "Shantae", year: 2002, developer: "WayForward", genre: "Platform", blurb: "It came out a year after everybody had moved on, and it’s the best-looking thing on the console. She dances, and turns into a monkey.", also: ["SHANTAE"], hue: 0.83),
        .init(rank: 13, title: "Metal Gear Solid", year: 2000, developer: "Konami", genre: "Stealth", blurb: "A whole one, not a cut-down one: cardboard boxes, radio calls, and guards who really do look behind them.", also: ["METAL GEAR", "Metal Gear Solid - Ghost Babel", "Metal Gear: Ghost Babel"], hue: 0.3),
        .init(rank: 14, title: "Final Fantasy Adventure", year: 1991, developer: "Square", genre: "Action role-playing", blurb: "It’s where the Mana games began, and it’s not kind to its characters. Take tissues, and a spare axe.", also: ["Mystic Quest", "FINAL FANTASY AD", "Seiken Densetsu"], hue: 0.35, note: "It was called Mystic Quest in Europe."),
        .init(rank: 15, title: "Castlevania II: Belmont’s Revenge", year: 1991, developer: "Konami", genre: "Action", blurb: "Slower than you’d like and all the better for it, with some of the best music there ever was for four channels.", also: ["Castlevania II - Belmont's Revenge", "Castlevania II: Belmont's Revenge", "CASTLEVANIA2 BEL"], hue: 0.72),
        .init(rank: 16, title: "Gargoyle’s Quest", year: 1990, developer: "Capcom", genre: "Action role-playing", blurb: "The little red demon who made Ghosts ’n Goblins such a misery gets his own story. He hovers.", also: ["Gargoyle's Quest", "GARGOYLE'S QUEST"], hue: 0.01),
        .init(rank: 17, title: "Mega Man V", year: 1994, developer: "Capcom", genre: "Action", blurb: "The other four borrowed their robots from the big ones. This one’s all its own, with planets for villains and a cat.", also: ["MEGAMAN5", "MEGAMAN V", "Rockman World 5"], hue: 0.57),
        .init(rank: 18, title: "Tetris DX", year: 1998, developer: "Nintendo", genre: "Puzzle", blurb: "The same again, in colour, and it remembers how well you did. That turns out to matter.", also: ["TETRIS DX"], hue: 0.68),
        .init(rank: 19, title: "Mole Mania", year: 1996, developer: "Nintendo", genre: "Puzzle", blurb: "Dig here, come up there, and drop a cabbage down the hole. Nobody bought it, and everybody should have.", also: ["MOLE MANIA"], hue: 0.09),
        .init(rank: 20, title: "Pokémon Trading Card Game", year: 1998, developer: "Hudson Soft", genre: "Cards", blurb: "Swap the cards you haven’t got the pocket money for. It teaches you properly, and then the clubs are ruthless.", also: ["Pokemon Trading Card Game", "POKECARD"], hue: 0.14),
        .init(rank: 21, title: "Mario Golf", year: 1999, developer: "Camelot", genre: "Golf role-playing", blurb: "You start as nobody, with a bag, and earn experience by golf. It has no business being this good.", also: ["MARIO GOLF"], hue: 0.33),
        .init(rank: 22, title: "Mario Tennis", year: 2000, developer: "Camelot", genre: "Tennis role-playing", blurb: "The same trick on a court: a school, a doubles partner, and a story about topspin.", also: ["MARIO TENNIS"], hue: 0.22),
        .init(rank: 23, title: "Trip World", year: 1992, developer: "Sunsoft", genre: "Platform", blurb: "Nearly everybody in it is just getting on with their day, and won’t hurt you unless you start it. It’s short, and beautiful.", also: ["TRIP WORLD"], hue: 0.45),
        .init(rank: 24, title: "Kid Icarus: Of Myths and Monsters", year: 1991, developer: "Nintendo", genre: "Action", blurb: "Up, and up again, with a bow and quite small wings. Mind the wizard who turns you into an aubergine.", also: ["Kid Icarus - Of Myths and Monsters", "KID ICARUS"], hue: 0.55),
        .init(rank: 25, title: "Game Boy Camera", year: 1998, developer: "Nintendo", genre: "Toy", blurb: "A camera, a drum machine and some alarming faces, in one cartridge. For a moment it was the smallest digital camera in the world.", also: ["Game Boy Camera Gold", "Pocket Camera", "GAMEBOYCAMERA"], hue: 0.85, note: "Cartridge ▸ Show the Camera Something holds a picture up to it. It can print, too."),
    ]
}

/// A program that comes with MacBoy.
struct Included: Identifiable {
    let file: String, title: String, detail: String, about: String, hue: Double
    var id: String { file }
    var url: URL? { AppSettings.resource("programs/\(file)") }
    static let all: [Included] = [
        .init(file: "Hello.asm", title: "Hello", detail: "Demo · Grey", about: "Ribbons that sway, some letters, a ball, and a tune. The pad pushes the ribbons, A changes the greys, and START stops the music.", hue: 0.20),
        .init(file: "Kite.asm", title: "Kite", detail: "Demo · Color", about: "A sky with a colour for every line, and land going by at four speeds. The pad pulls the kite, and A’s another time of day.", hue: 0.57),
        .init(file: "Pollen.asm", title: "Pollen", detail: "Game · Grey or Color", about: "You’re a bee. Fill the hive before dusk, and mind the wasps. START to play, the pad to fly, and A to hurry. The best score’s kept in the cartridge.", hue: 0.12),
    ]
}
