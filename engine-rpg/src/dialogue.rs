use std::fmt;

use crate::text::{char_count, reveal};

/// Most choices one node may offer (keeps menus on screen).
pub const MAX_CHOICES: usize = 8;

/// One option the player can pick at the end of a node.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub text: String,
    /// Id of the node it leads to; `None` ends the conversation.
    pub next: Option<String>,
}

/// One screen of dialogue: who speaks, what they say, and where it goes next.
/// A node leads to another via `next`, or offers `choices`, never both; with
/// neither, the conversation ends after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: String,
    pub speaker: String,
    pub text: String,
    pub choices: Vec<Choice>,
    pub next: Option<String>,
    /// Reported to the game (see [`Conversation::take_events`]) when the node
    /// starts, e.g. `"give_key"` or `"quest_done"`.
    pub event: Option<String>,
}

impl Node {
    pub fn say(id: &str, speaker: &str, text: &str) -> Self {
        Self {
            id: id.to_string(),
            speaker: speaker.to_string(),
            text: text.to_string(),
            choices: Vec::new(),
            next: None,
            event: None,
        }
    }

    /// Continue to node `id` after this one.
    pub fn then(mut self, id: &str) -> Self {
        self.next = Some(id.to_string());
        self
    }

    /// Adds a choice leading to node `next`, or ending the conversation if `None`.
    pub fn choice(mut self, text: &str, next: Option<&str>) -> Self {
        self.choices.push(Choice { text: text.to_string(), next: next.map(str::to_string) });
        self
    }

    pub fn with_event(mut self, event: &str) -> Self {
        self.event = Some(event.to_string());
        self
    }
}

/// The script has a mistake; the message says which node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueError(pub String);

impl fmt::Display for DialogueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "dialogue error: {}", self.0)
    }
}

impl std::error::Error for DialogueError {}

/// A checked set of nodes. The first node is where the conversation starts.
/// Nodes may loop back to earlier ones (e.g. a "anything else?" menu).
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    nodes: Vec<Node>,
}

impl Script {
    /// Checks the nodes: at least one, unique ids, every `next` and choice
    /// target exists, no node has both `next` and choices, no empty text, and
    /// at most [`MAX_CHOICES`] choices.
    pub fn new(nodes: Vec<Node>) -> Result<Script, DialogueError> {
        if nodes.is_empty() {
            return Err(DialogueError("a script needs at least one node".into()));
        }
        let err = |m: String| Err(DialogueError(m));
        for (i, n) in nodes.iter().enumerate() {
            if nodes[..i].iter().any(|o| o.id == n.id) {
                return err(format!("two nodes are called '{}'", n.id));
            }
            if n.text.trim().is_empty() {
                return err(format!("node '{}' has no text", n.id));
            }
            if n.next.is_some() && !n.choices.is_empty() {
                return err(format!("node '{}' has both 'next' and choices", n.id));
            }
            if n.choices.len() > MAX_CHOICES {
                return err(format!("node '{}' has more than {MAX_CHOICES} choices", n.id));
            }
            let targets = n.next.iter().chain(n.choices.iter().filter_map(|c| c.next.as_ref()));
            for target in targets {
                if !nodes.iter().any(|o| &o.id == target) {
                    return err(format!("node '{}' leads to '{target}', which doesn't exist", n.id));
                }
            }
        }
        Ok(Script { nodes })
    }

    /// A linear script: `text` split into pages at blank lines, all spoken by
    /// `speaker`. Handy for plain `text` properties written in Tiled.
    pub fn from_pages(speaker: &str, text: &str) -> Result<Script, DialogueError> {
        let normalized = text.replace("\r\n", "\n");
        let pages: Vec<&str> = normalized
            .split("\n\n")
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        if pages.is_empty() {
            return Err(DialogueError("dialogue text is empty".into()));
        }
        let nodes = pages
            .iter()
            .enumerate()
            .map(|(i, page)| {
                let node = Node::say(&i.to_string(), speaker, page);
                if i + 1 < pages.len() { node.then(&(i + 1).to_string()) } else { node }
            })
            .collect();
        Script::new(nodes)
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// A conversation in progress: a script plus a typewriter effect, a choice
/// cursor and a queue of events. It does no drawing or input handling.
///
/// Each frame: call [`update`](Self::update) with the frame time; on the
/// "confirm" key call [`advance`](Self::advance); on up/down call
/// [`select_prev`](Self::select_prev) / [`select_next`](Self::select_next);
/// draw [`speaker`](Self::speaker), [`visible_lines`](Self::visible_lines) and,
/// once [`is_complete`](Self::is_complete), [`choices`](Self::choices) with the
/// cursor at [`selected`](Self::selected). Stop when
/// [`is_finished`](Self::is_finished).
pub struct Conversation {
    script: Script,
    current: usize,
    wrap: Box<dyn Fn(&str) -> Vec<String>>,
    lines: Vec<String>,
    total: usize,
    shown: f32,
    /// Typewriter speed in characters per second. Zero or negative shows each page at once.
    pub chars_per_second: f32,
    selected: usize,
    finished: bool,
    events: Vec<String>,
}

impl Conversation {
    /// Starts at the script's first node. `wrap` turns a node's text into
    /// display lines (typically `wrap_text` with the box width and the font).
    pub fn start(script: Script, wrap: impl Fn(&str) -> Vec<String> + 'static) -> Self {
        let mut c = Self {
            script,
            current: 0,
            wrap: Box::new(wrap),
            lines: Vec::new(),
            total: 0,
            shown: 0.0,
            chars_per_second: 45.0,
            selected: 0,
            finished: false,
            events: Vec::new(),
        };
        c.enter(0);
        c
    }

    fn enter(&mut self, index: usize) {
        self.current = index;
        let node = &self.script.nodes[index];
        self.lines = (self.wrap)(&node.text);
        self.total = char_count(&self.lines);
        self.shown = 0.0;
        self.selected = 0;
        if let Some(event) = &node.event {
            self.events.push(event.clone());
        }
    }

    fn node(&self) -> &Node {
        &self.script.nodes[self.current]
    }

    /// Advances the typewriter by `dt` seconds.
    pub fn update(&mut self, dt: f32) {
        if self.finished || self.is_complete() {
            return;
        }
        let speed = self.chars_per_second;
        if speed.is_finite() && speed > 0.0 {
            if dt.is_finite() && dt > 0.0 {
                self.shown += speed * dt;
            }
        } else {
            self.shown = self.total as f32;
        }
    }

    /// Whether the whole page is showing.
    pub fn is_complete(&self) -> bool {
        self.shown >= self.total as f32
    }

    /// The "confirm" key. While text is still typing it shows the rest of the
    /// page; once complete it follows the node's `next` or the selected
    /// choice, or ends the conversation.
    pub fn advance(&mut self) {
        if self.finished {
            return;
        }
        if !self.is_complete() {
            self.shown = self.total as f32;
            return;
        }
        let node = self.node();
        let next = if node.choices.is_empty() {
            node.next.clone()
        } else {
            node.choices[self.selected.min(node.choices.len() - 1)].next.clone()
        };
        match next.and_then(|id| self.script.nodes.iter().position(|n| n.id == id)) {
            Some(index) => self.enter(index),
            None => self.finished = true,
        }
    }

    /// Moves the choice cursor down, wrapping to the top. Does nothing
    /// unless the page is complete and has choices.
    pub fn select_next(&mut self) {
        let n = self.choices().len();
        if n > 0 {
            self.selected = (self.selected + 1) % n;
        }
    }

    /// Moves the choice cursor up, wrapping to the bottom.
    pub fn select_prev(&mut self) {
        let n = self.choices().len();
        if n > 0 {
            self.selected = (self.selected + n - 1) % n;
        }
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    pub fn speaker(&self) -> &str {
        &self.node().speaker
    }

    /// The whole page, wrapped.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The part of the page typed so far; same line count as [`lines`](Self::lines).
    pub fn visible_lines(&self) -> Vec<String> {
        reveal(&self.lines, self.shown as usize)
    }

    /// The choices to show: empty until the page is complete.
    pub fn choices(&self) -> &[Choice] {
        if self.is_complete() { &self.node().choices } else { &[] }
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Events from nodes entered since the last call, oldest first.
    pub fn take_events(&mut self) -> Vec<String> {
        std::mem::take(&mut self.events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::wrap_text;

    fn wrap20(s: &str) -> Vec<String> {
        wrap_text(s, 20.0, |t| t.chars().count() as f32)
    }

    fn talk(script: Script) -> Conversation {
        Conversation::start(script, wrap20)
    }

    fn finish_page(c: &mut Conversation) {
        c.update(100.0);
        assert!(c.is_complete());
    }

    fn hermit() -> Script {
        Script::new(vec![
            Node::say("hello", "Hermit", "Care for some advice?")
                .choice("Yes please", Some("advice"))
                .choice("No thanks", Some("bye"))
                .choice("Tell me again", Some("hello")),
            Node::say("advice", "Hermit", "Trust no tree.").with_event("tip"),
            Node::say("bye", "Hermit", "Suit yourself."),
        ])
        .unwrap()
    }

    #[test]
    fn from_pages_splits_on_blank_lines() {
        let s = Script::from_pages("Elder", "Hello there.\n\n  Second page.  \r\n\r\nThird.").unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s.node("1").unwrap().text, "Second page.");
        assert_eq!(s.node("0").unwrap().next.as_deref(), Some("1"));
        assert_eq!(s.node("2").unwrap().next, None);
        assert!(Script::from_pages("x", "  \n\n ").is_err());
    }

    #[test]
    fn typewriter_reveals_over_time_and_keeps_the_layout() {
        let mut c = talk(Script::from_pages("A", "The quick brown fox jumps over").unwrap());
        c.chars_per_second = 10.0;
        let full = c.lines().to_vec();
        assert_eq!(full, ["The quick brown fox", "jumps over"]);
        assert_eq!(c.visible_lines(), ["", ""]);
        c.update(0.5); // 5 chars
        assert_eq!(c.visible_lines(), ["The q", ""]);
        assert!(!c.is_complete());
        c.update(1.5); // 20 chars: first line is 19, one into the second
        assert_eq!(c.visible_lines(), ["The quick brown fox", "j"]);
        c.update(10.0);
        assert!(c.is_complete());
        assert_eq!(c.visible_lines(), full);
    }

    #[test]
    fn advance_first_completes_the_page_then_moves_on() {
        let mut c = talk(Script::from_pages("A", "First page.\n\nSecond page.").unwrap());
        assert!(!c.is_complete());
        c.advance(); // skip the typing
        assert!(c.is_complete());
        assert_eq!(c.visible_lines(), c.lines());
        c.advance(); // next page
        assert_eq!(c.lines(), ["Second page."]);
        assert!(!c.is_complete(), "the new page starts typing from the beginning");
        c.advance();
        c.advance();
        assert!(c.is_finished());
        c.advance(); // harmless once finished
        assert!(c.is_finished());
    }

    #[test]
    fn instant_text_when_speed_is_zero_or_invalid() {
        for speed in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            let mut c = talk(Script::from_pages("A", "Hello").unwrap());
            c.chars_per_second = speed;
            c.update(0.016);
            assert!(c.is_complete(), "speed {speed}");
        }
    }

    #[test]
    fn bad_frame_times_do_not_move_the_typewriter() {
        let mut c = talk(Script::from_pages("A", "Hello there").unwrap());
        for dt in [f32::NAN, -1.0, 0.0, f32::NEG_INFINITY] {
            c.update(dt);
        }
        assert_eq!(c.visible_lines(), [""]);
    }

    #[test]
    fn choices_appear_only_when_the_page_is_complete() {
        let mut c = talk(hermit());
        assert!(c.choices().is_empty());
        c.select_next(); // ignored while typing
        assert_eq!(c.selected(), 0);
        finish_page(&mut c);
        assert_eq!(c.choices().len(), 3);
        assert_eq!(c.choices()[0].text, "Yes please");
    }

    #[test]
    fn cursor_wraps_both_ways() {
        let mut c = talk(hermit());
        finish_page(&mut c);
        c.select_prev();
        assert_eq!(c.selected(), 2);
        c.select_next();
        assert_eq!(c.selected(), 0);
        c.select_next();
        assert_eq!(c.selected(), 1);
    }

    #[test]
    fn choosing_follows_the_branch_and_reports_events() {
        let mut c = talk(hermit());
        finish_page(&mut c);
        c.advance(); // "Yes please"
        assert_eq!(c.lines(), ["Trust no tree."]);
        assert_eq!(c.take_events(), ["tip"]);
        assert!(c.take_events().is_empty(), "events are reported once");
        finish_page(&mut c);
        c.advance();
        assert!(c.is_finished());
    }

    #[test]
    fn the_other_branch_has_no_event() {
        let mut c = talk(hermit());
        finish_page(&mut c);
        c.select_next();
        c.advance(); // "No thanks"
        assert_eq!(c.lines(), ["Suit yourself."]);
        assert!(c.take_events().is_empty());
    }

    #[test]
    fn a_choice_can_loop_back_and_the_cursor_resets() {
        let mut c = talk(hermit());
        finish_page(&mut c);
        c.select_prev(); // "Tell me again" loops to the same node
        c.advance();
        assert_eq!(c.lines(), ["Care for some", "advice?"]); // 21 chars wraps at 20
        assert!(!c.is_finished());
        assert_eq!(c.selected(), 0);
    }

    #[test]
    fn a_choice_with_no_target_ends_the_conversation() {
        let s = Script::new(vec![Node::say("a", "X", "Leave?").choice("Yes", None).choice("No", Some("a"))]).unwrap();
        let mut c = talk(s);
        finish_page(&mut c);
        c.advance();
        assert!(c.is_finished());
    }

    #[test]
    fn the_first_nodes_event_is_ready_immediately() {
        let s = Script::new(vec![Node::say("a", "X", "Hi").with_event("met")]).unwrap();
        let mut c = talk(s);
        assert_eq!(c.take_events(), ["met"]);
    }

    #[test]
    fn mistakes_in_scripts_are_reported_by_node() {
        let msg = |nodes: Vec<Node>| Script::new(nodes).unwrap_err().0;
        assert!(msg(vec![]).contains("at least one"));
        assert!(msg(vec![Node::say("a", "X", "hi"), Node::say("a", "X", "hi")]).contains("'a'"));
        assert!(msg(vec![Node::say("a", "X", "  ")]).contains("no text"));
        assert!(msg(vec![Node::say("a", "X", "hi").then("zzz")]).contains("'zzz'"));
        assert!(msg(vec![Node::say("a", "X", "hi").choice("c", Some("zzz"))]).contains("'zzz'"));
        assert!(msg(vec![Node::say("a", "X", "hi").then("a").choice("c", None)]).contains("both"));
        let mut many = Node::say("a", "X", "hi");
        for _ in 0..=MAX_CHOICES {
            many = many.choice("c", None);
        }
        assert!(msg(vec![many]).contains("more than"));
    }
}
