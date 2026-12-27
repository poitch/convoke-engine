# Cards of our own

This is the place for cards that XMage does not have, written the way XMage writes its own, in Java 8 and
against the same classes. So they could be offered to XMage, and are read by the same machine.
They are built into the engine. Each says at the top what it was printed as:

```java
// UNF 107 COMMON _____ Goblin
```

Once XMage has a card, its own is used, and `cards` says so. Then ours can go.

**The cards themselves are not here yet**, only the rules that they share:

- `convoke/stickers`: stickers (rule 123), with all 48 sheets and their 96 abilities.
- `convoke/attractions`: how Attractions (rule 718) are opened and visited, and the junkyard.
- `convoke/dice`: changing what a die came to, and counting dice.
- `convoke/rules`: the rest, such as space sculptor, changing words in a text, and lands that somebody else taps.

`src/vm/ours.rs` calls these from XMage's own classes, so no game starts without them.
