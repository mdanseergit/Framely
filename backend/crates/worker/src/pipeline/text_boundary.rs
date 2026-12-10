//! Shared language-aware sentence boundary and completeness validator used identically
//! by `story.rs` (selector + critic) and `framely eval-clips` (independent Whisper audit).

fn normalize_lang(lang: &str) -> &str {
    let l = lang.trim();
    if let Some((prefix, _)) = l.split_once(['-', '_']) {
        prefix
    } else {
        l
    }
}

fn clean_token(tok: &str) -> String {
    tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
        .to_lowercase()
}

pub fn has_terminal_punct(text: &str) -> bool {
    let t = text.trim();
    t.ends_with('.')
        || t.ends_with('!')
        || t.ends_with('?')
        || t.ends_with('。')
        || t.ends_with('！')
        || t.ends_with('？')
}

/// True when the text ends with a visibly sliced word (`"we-"`), trailing ellipsis, or trailing
/// clause separator (`,`, `;`, `:`, `—`). Silence never overrides this.
pub fn ends_with_cut_token(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return true;
    }
    if t.ends_with("...")
        || t.ends_with('…')
        || t.ends_with(',')
        || t.ends_with(';')
        || t.ends_with(':')
        || t.ends_with('—')
        || t.ends_with('-')
    {
        return true;
    }
    let last_raw = t.split_whitespace().last().unwrap_or("");
    let stripped_punct = last_raw.trim_end_matches(['.', '!', '?', '"', '\'', ')', ']']);
    stripped_punct.ends_with('-')
}

/// Language-aware non-terminal endings (prepositions, conjunctions, articles/determiners,
/// auxiliaries, incomplete modal leads like `"willing"`, and non-English equivalents for `es/fr/de/pt/ja/ko`).
pub fn is_non_terminal_token_lang(tok: &str, lang: &str) -> bool {
    let c = clean_token(tok);
    if c.is_empty() {
        return true;
    }
    let lang_code = normalize_lang(lang).to_ascii_lowercase();
    let en_non_term = matches!(
        c.as_str(),
        // Articles & determiners / possessives
        "a" | "an"
            | "the"
            | "this"
            | "that"
            | "these"
            | "those"
            | "my"
            | "your"
            | "his"
            | "her"
            | "its"
            | "our"
            | "their"
            | "some"
            | "any"
            | "every"
            | "each"
            | "no"
            | "such"
            // Prepositions
            | "to"
            | "of"
            | "in"
            | "for"
            | "with"
            | "on"
            | "at"
            | "by"
            | "from"
            | "as"
            | "into"
            | "onto"
            | "about"
            | "between"
            | "through"
            | "during"
            | "without"
            | "against"
            | "toward"
            | "towards"
            | "among"
            | "around"
            | "over"
            | "under"
            | "above"
            | "below"
            | "per"
            | "via"
            | "than"
            // Conjunctions / subordinators
            | "and"
            | "but"
            | "or"
            | "nor"
            | "so"
            | "yet"
            | "because"
            | "if"
            | "when"
            | "while"
            | "whereas"
            | "although"
            | "though"
            | "unless"
            | "until"
            | "since"
            | "where"
            | "whether"
            // Auxiliaries, modals, incomplete infinitive/participle leads
            | "am"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "being"
            | "been"
            | "has"
            | "have"
            | "had"
            | "do"
            | "does"
            | "did"
            | "will"
            | "would"
            | "can"
            | "could"
            | "should"
            | "shall"
            | "may"
            | "might"
            | "must"
            | "willing"
            | "trying"
            | "going"
            | "want"
            | "wanted"
            | "need"
            | "needed"
            | "having"
            | "getting"
            | "making"
            | "actually"
            | "really"
            | "very"
            | "quite"
            | "almost"
            // Dangling nominative/object pronouns at tail
            | "he"
            | "she"
            | "we"
            | "they"
            | "you"
            | "i"
            | "who"
            | "whom"
            | "whose"
            | "which"
    );
    if en_non_term && (lang_code.is_empty() || lang_code == "en") {
        return true;
    }

    let extra_non_term = match lang_code.as_str() {
        "es" => matches!(
            c.as_str(),
            "el" | "la"
                | "los"
                | "las"
                | "un"
                | "una"
                | "unos"
                | "unas"
                | "de"
                | "del"
                | "al"
                | "en"
                | "con"
                | "por"
                | "para"
                | "sin"
                | "sobre"
                | "entre"
                | "hacia"
                | "hasta"
                | "y"
                | "e"
                | "o"
                | "u"
                | "pero"
                | "sino"
                | "porque"
                | "que"
                | "quien"
                | "como"
                | "cuando"
                | "donde"
                | "si"
                | "es"
                | "son"
                | "era"
                | "estaba"
                | "fue"
                | "ha"
                | "han"
                | "va"
                | "puede"
                | "quiere"
        ),
        "fr" => matches!(
            c.as_str(),
            "le" | "la"
                | "les"
                | "un"
                | "une"
                | "des"
                | "du"
                | "de"
                | "à"
                | "au"
                | "aux"
                | "en"
                | "dans"
                | "avec"
                | "pour"
                | "par"
                | "sans"
                | "sur"
                | "sous"
                | "entre"
                | "vers"
                | "et"
                | "ou"
                | "mais"
                | "donc"
                | "car"
                | "parce"
                | "que"
                | "qui"
                | "quoi"
                | "comme"
                | "quand"
                | "si"
                | "est"
                | "sont"
                | "était"
                | "a"
                | "ont"
                | "va"
                | "veut"
                | "peut"
        ),
        "de" => matches!(
            c.as_str(),
            "der"
                | "die"
                | "das"
                | "ein"
                | "eine"
                | "einen"
                | "einem"
                | "und"
                | "oder"
                | "aber"
                | "denn"
                | "weil"
                | "dass"
                | "ob"
                | "wenn"
                | "als"
                | "wie"
                | "wo"
                | "in"
                | "im"
                | "an"
                | "am"
                | "auf"
                | "aus"
                | "bei"
                | "mit"
                | "nach"
                | "von"
                | "vor"
                | "zu"
                | "zum"
                | "zur"
                | "für"
                | "über"
                | "unter"
                | "ist"
                | "sind"
                | "war"
                | "hat"
                | "haben"
                | "wird"
                | "kann"
                | "will"
        ),
        "pt" => matches!(
            c.as_str(),
            "o" | "a"
                | "os"
                | "as"
                | "um"
                | "uma"
                | "de"
                | "do"
                | "da"
                | "dos"
                | "das"
                | "em"
                | "no"
                | "na"
                | "com"
                | "por"
                | "para"
                | "sem"
                | "sobre"
                | "entre"
                | "até"
                | "e"
                | "ou"
                | "mas"
                | "porque"
                | "que"
                | "quem"
                | "como"
                | "quando"
                | "onde"
                | "se"
                | "é"
                | "são"
                | "era"
                | "foi"
                | "tem"
                | "vai"
                | "pode"
        ),
        _ => en_non_term,
    };

    if extra_non_term {
        return true;
    }

    // Japanese / Korean trailing incomplete particle/conjunction suffixes (CJK often omits spaces)
    let t_end = tok
        .trim()
        .trim_end_matches(['.', '!', '?', '。', '！', '？']);
    let ja_ko_suffixes = [
        "は",
        "が",
        "を",
        "に",
        "で",
        "と",
        "から",
        "まで",
        "けれど",
        "けど",
        "ので",
        "のに",
        "て",
        "って",
        "の",
        "や",
        "へ",
        "은",
        "는",
        "이",
        "가",
        "을",
        "를",
        "에",
        "에서",
        "의",
        "와",
        "과",
        "하고",
        "그리고",
        "하지만",
        "그런데",
        "그래서",
        "때문에",
    ];
    if ja_ko_suffixes.iter().any(|suf| {
        t_end == *suf
            || ((lang_code == "ja" || lang_code == "ko" || t_end.chars().any(|ch| ch > '\u{3000}'))
                && t_end.ends_with(suf))
    }) {
        return true;
    }

    // For empty/auto lang hint, catch ES/FR/DE/PT core closed-class function tails too
    if lang_code.is_empty() {
        return is_non_terminal_token_lang(tok, "es")
            || is_non_terminal_token_lang(tok, "fr")
            || is_non_terminal_token_lang(tok, "de")
            || is_non_terminal_token_lang(tok, "pt");
    }

    false
}

/// True whenever `text` ends on a cut token, clause punctuation, or non-terminal part of speech.
pub fn ends_with_non_terminal(text: &str, lang: &str) -> bool {
    if ends_with_cut_token(text) {
        return true;
    }
    let trimmed = text.trim();
    let has_term = has_terminal_punct(trimmed);
    let without_punct = trimmed.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '\'');
    let words: Vec<&str> = without_punct.split_whitespace().collect();
    let last_word = words.last().copied().unwrap_or("");
    if last_word.is_empty() {
        return true;
    }
    let last_clean = clean_token(last_word);
    let prev_clean = words
        .len()
        .checked_sub(2)
        .and_then(|i| words.get(i))
        .map(|w| clean_token(w))
        .unwrap_or_default();

    // Valid English demonstrative/adverbial closures with terminal punctuation:
    // e.g. "pivoted to this.", "do this?", "somewhere in between.", "No, no."
    if has_term
        && (normalize_lang(lang).is_empty() || normalize_lang(lang).eq_ignore_ascii_case("en"))
    {
        if last_clean == "between" && prev_clean == "in" {
            return false;
        }
        if matches!(last_clean.as_str(), "this" | "that")
            && matches!(
                prev_clean.as_str(),
                "to" | "for"
                    | "like"
                    | "of"
                    | "with"
                    | "about"
                    | "do"
                    | "did"
                    | "does"
                    | "see"
                    | "saw"
                    | "know"
                    | "knew"
                    | "is"
                    | "was"
                    | "be"
                    | "doing"
                    | "done"
                    | "get"
                    | "got"
            )
        {
            return false;
        }
        if last_clean == "no" && prev_clean == "no" {
            return false;
        }
    }

    is_non_terminal_token_lang(last_word, lang)
}

fn final_clause(text: &str) -> &str {
    let trimmed = text.trim();
    if let Some(pos) = trimmed.rfind(['.', '!', '?', '。', '！', '？']) {
        let after = trimmed[pos + 1..].trim();
        if !after.is_empty() {
            return after;
        }
        let prefix = trimmed[..pos].trim();
        if let Some(prev) = prefix.rfind(['.', '!', '?', '。', '！', '？']) {
            return prefix[prev + 1..].trim();
        }
        return prefix;
    }
    trimmed
}

fn clause_has_predicate(clause: &str, lang: &str) -> bool {
    let code = normalize_lang(lang).to_ascii_lowercase();
    if matches!(code.as_str(), "ja" | "ko") {
        let trimmed = clause.trim();
        let endings = [
            "です",
            "ます",
            "ました",
            "ません",
            "でした",
            "だ",
            "た",
            "ない",
            "니다",
            "습니다",
            "어요",
            "아요",
            "요",
            "다",
        ];
        return endings.iter().any(|e| trimmed.ends_with(e)) || trimmed.chars().count() >= 6;
    }

    let tokens: Vec<String> = clause
        .split_whitespace()
        .map(clean_token)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.len() < 3 {
        return false;
    }

    let has_verb_token = tokens.iter().enumerate().any(|(idx, t)| {
        let prev = idx
            .checked_sub(1)
            .and_then(|p| tokens.get(p))
            .map(|s| s.as_str())
            .unwrap_or("");
        let subject_or_aux_prev = matches!(
            prev,
            "i" | "you"
                | "we"
                | "they"
                | "he"
                | "she"
                | "it"
                | "to"
                | "can"
                | "will"
                | "would"
                | "should"
                | "could"
                | "must"
                | "don't"
                | "doesn't"
                | "didn't"
        );
        t.contains('\'')
            || matches!(
                t.as_str(),
                "is" | "are"
                    | "was"
                    | "were"
                    | "be"
                    | "been"
                    | "am"
                    | "has"
                    | "have"
                    | "had"
                    | "do"
                    | "does"
                    | "did"
                    | "can"
                    | "could"
                    | "will"
                    | "would"
                    | "should"
                    | "shall"
                    | "may"
                    | "might"
                    | "must"
                    | "think"
                    | "know"
                    | "feels"
                    | "wanted"
                    | "needed"
                    | "got"
                    | "goes"
                    | "went"
                    | "came"
                    | "made"
                    | "took"
                    | "gave"
                    | "saw"
                    | "works"
                    | "worked"
                    | "means"
                    | "said"
                    | "added"
                    | "visited"
                    | "started"
                    | "equals"
                    | "gives"
                    | "leaves"
                    | "becomes"
                    | "buy"
                    // Non-English unambiguous finite verbs/auxiliaries
                    | "es"
                    | "son"
                    | "fue"
                    | "tiene"
                    | "tienen"
                    | "puede"
                    | "hay"
                    | "hace"
                    | "est"
                    | "sont"
                    | "fait"
                    | "peut"
                    | "ist"
                    | "sind"
                    | "kann"
                    | "wird"
                    | "é"
                    | "são"
                    | "tem"
            )
            || (subject_or_aux_prev
                && matches!(
                    t.as_str(),
                    "want"
                        | "need"
                        | "get"
                        | "go"
                        | "come"
                        | "make"
                        | "take"
                        | "give"
                        | "see"
                        | "work"
                        | "mean"
                        | "start"
                        | "run"
                        | "stay"
                        | "look"
                        | "show"
                        | "help"
                        | "build"
                        | "train"
                        | "use"
                        | "stand"
                        | "wait"
                        | "feel"
                        | "put"
                ))
            || (t.len() >= 5
                && (t.ends_with("ed")
                    || t.ends_with("ing")
                    || t.ends_with("ize")
                    || t.ends_with("ate")
                    || t.ends_with("ify")))
    });

    if !has_verb_token {
        return false;
    }

    // Disallow tailing subordinator fragments with no finite verb after the final marker
    let tail_window = if tokens.len() > 14 {
        &tokens[tokens.len() - 14..]
    } else {
        &tokens[..]
    };
    if let Some(first) = tail_window.first() {
        if matches!(
            first.as_str(),
            "because" | "although" | "unless" | "whether" | "since" | "while"
        ) && tail_window.len() <= 4
        {
            return false;
        }
    }
    true
}

/// Syntactic completeness check on the closing clause of a clip.
/// Never accepts a trailing non-terminal token or cut fragment.
pub fn has_syntactically_complete_ending(text: &str, lang: &str) -> bool {
    if ends_with_non_terminal(text, lang) {
        return false;
    }
    let clause = final_clause(text);
    if ends_with_non_terminal(clause, lang) {
        return false;
    }
    clause_has_predicate(clause, lang)
}

/// Independent end-boundary verdict shared between selector critic & `framely eval-clips`.
/// Silence/pause NEVER overrides a non-terminal ending (`"from"`, `"we-"`, `"willing"`, etc.).
/// Unpunctuated trailing text passes ONLY when syntactically complete AND followed by a real pause.
pub fn evaluate_end_clean(text: &str, lang: &str, has_real_pause: bool) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if ends_with_non_terminal(trimmed, lang) {
        return false;
    }
    let clause = final_clause(trimmed);
    let clause_words = clause.split_whitespace().count();
    if has_terminal_punct(trimmed) {
        // Avoid passing torn 1-2 word punctuation shards like `"Are."` when the clip just stopped there.
        let total_words = trimmed.split_whitespace().count();
        return total_words >= 4 && (clause_words >= 2 || has_real_pause);
    }
    has_real_pause && has_syntactically_complete_ending(trimmed, lang)
}

/// Independent start-boundary verdict catching unresolved conjunctions/pronouns and mid-word splits
/// (e.g. `"them selves..."`, `"they scared..."`, `"where m..."`, `"and..."`, `"that we..."`).
pub fn evaluate_start_clean(text: &str, lang: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let first_raw = tokens.first().copied().unwrap_or("");
    let first_clean = clean_token(first_raw);
    if first_clean.is_empty() || first_raw.starts_with('-') {
        return false;
    }
    // Catch mid-word split fragments (`"them selves..."`)
    if first_clean == "them"
        && tokens
            .get(1)
            .map(|w| clean_token(w) == "selves")
            .unwrap_or(false)
    {
        return false;
    }
    let en_dangling = matches!(
        first_clean.as_str(),
        "and"
            | "but"
            | "or"
            | "so"
            | "nor"
            | "yet"
            | "because"
            | "then"
            | "therefore"
            | "however"
            | "meanwhile"
            | "anyway"
            | "which"
            | "who"
            | "whom"
            | "whose"
            | "where"
            | "this"
            | "that"
            | "these"
            | "those"
            | "it"
            | "it's"
            | "its"
            | "they"
            | "they're"
            | "they've"
            | "them"
            | "he"
            | "he's"
            | "she"
            | "she's"
            | "also"
            | "furthermore"
            | "moreover"
            | "instead"
    );
    if en_dangling {
        return false;
    }

    let code = normalize_lang(lang).to_ascii_lowercase();
    let other_dangling = match code.as_str() {
        "es" => matches!(
            first_clean.as_str(),
            "y" | "e" | "pero" | "o" | "porque" | "entonces" | "además" | "que" | "eso" | "esto"
        ),
        "fr" => matches!(
            first_clean.as_str(),
            "et" | "mais" | "ou" | "donc" | "car" | "alors" | "ensuite" | "que" | "ça"
        ),
        "de" => matches!(
            first_clean.as_str(),
            "und" | "aber" | "oder" | "denn" | "weil" | "dann" | "deshalb" | "dass" | "das"
        ),
        "pt" => matches!(
            first_clean.as_str(),
            "e" | "mas" | "ou" | "porque" | "então" | "isso" | "isto" | "que"
        ),
        _ => matches!(
            first_clean.as_str(),
            "y" | "pero" | "entonces" | "et" | "mais" | "und" | "aber" | "mas" | "então"
        ),
    };
    !other_dangling
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_failing_examples_never_pass_even_with_silence() {
        // Real false-positive caught in N6 passing sample 2:
        assert!(!evaluate_end_clean(
            "leading to this kind of slight deviation from",
            "en",
            true
        ));
        // Real cut word failure from interview clip 3:
        assert!(!evaluate_end_clean(
            "those guys will look bad if they don't do the right thing and often we-",
            "en",
            true
        ));
        // Real cut / dangling preposition / incomplete infinitive NEVER pass:
        assert!(!evaluate_end_clean(
            "talk to like anyone who knew anything about trucking it was willing",
            "en",
            true
        ));
        // Valid terminal demonstrative/adverbial closures DO pass:
        assert!(evaluate_end_clean(
            "When the pandemic started, they pivoted to this.",
            "en",
            true
        ));
        assert!(evaluate_end_clean(
            "Most of them sit somewhere in between.",
            "en",
            true
        ));
        assert!(!ends_with_non_terminal("How do you do this?", "en"));
    }

    #[test]
    fn unpunctuated_complete_vs_incomplete_requires_pause_and_predicate() {
        // Complete clause WITH real pause -> passes
        assert!(evaluate_end_clean(
            "I visited Delhi, Akra and Mumbai",
            "en",
            true
        ));
        assert!(evaluate_end_clean(
            "we also have added some protein and some carbs into our bag",
            "en",
            true
        ));
        // Complete unpunctuated clause WITHOUT pause -> fails
        assert!(!evaluate_end_clean(
            "we also have added some protein and some carbs into our bag",
            "en",
            false
        ));
        // Non-terminal noun phrase without predicate -> fails even with pause
        assert!(!evaluate_end_clean("the slow train station", "en", true));
    }

    #[test]
    fn multilingual_non_terminal_endings_rejected() {
        assert!(!evaluate_end_clean("y entonces fuimos a", "es", true));
        assert!(evaluate_end_clean(
            "El modelo tiene mucha memoria.",
            "es",
            false
        ));
        assert!(!evaluate_end_clean("mais je pense que", "fr", true));
        assert!(!evaluate_end_clean("und wir gehen mit", "de", true));
        assert!(!evaluate_end_clean("porque ele foi para", "pt", true));
        assert!(!evaluate_end_clean("今日は電車で", "ja", true));
        assert!(!evaluate_end_clean("그리고 우리는", "ko", true));
    }

    #[test]
    fn dangling_and_split_starts_rejected() {
        assert!(!evaluate_start_clean("where m, we know that r", "en"));
        assert!(!evaluate_start_clean(
            "that we do interpretability research",
            "en"
        ));
        assert!(!evaluate_start_clean("And we started inthropic", "en"));
        assert!(!evaluate_start_clean(
            "They scared off all the other people",
            "en"
        ));
        assert!(!evaluate_start_clean("them selves into experts", "en"));
        assert!(!evaluate_start_clean("pero cuando llegamos", "es"));
        assert!(evaluate_start_clean(
            "How does it feel on the inside?",
            "en"
        ));
    }
}
