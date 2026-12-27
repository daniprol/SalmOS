//! What SalmOS knows about the languages of code: how comments and texts begin, and which words are special.
//! It is one table, and a new language is one more entry.

use os_core::MarkLook;

/// A comment or a text that can go on over several lines.
pub struct Block {
    pub start: &'static str,
    pub end: &'static str,
    pub look: MarkLook,
}

/// What a word in front of a sign such as `:` is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// `name(` is a function, and `Name` is a type.
    Code,
    /// `name:` and `name =` say what comes after them.
    Data,
    /// The words between `<` and `>` are special, and all others are not.
    Markup,
    Markdown,
}

/// Around the lines of code in Markdown.
pub const FENCE: &str = "```";

pub struct Language {
    /// Endings of files, or whole names such as `Makefile`, with a space between them.
    pub files: &'static str,
    pub shape: Shape,
    /// What begins a comment that ends with the line.
    pub comments: &'static [&'static str],
    pub blocks: &'static [Block],
    /// Each of these letters begins and ends a text on one line.
    pub quotes: &'static str,
    /// With a space between them.
    pub keywords: &'static str,
    /// Whether `SELECT` is the same as `select`.
    pub any_case: bool,
}

const fn comment(start: &'static str, end: &'static str) -> Block {
    Block { start, end, look: MarkLook::Comment }
}

const fn words(start: &'static str, end: &'static str) -> Block {
    Block { start, end, look: MarkLook::Words }
}

/// What most entries begin with.
const CODE: Language = Language {
    files: "",
    shape: Shape::Code,
    comments: &["//"],
    blocks: &[comment("/*", "*/")],
    quotes: "\"'",
    keywords: "",
    any_case: false,
};
const DATA: Language = Language {
    shape: Shape::Data,
    comments: &["#"],
    blocks: &[],
    keywords: "true false null",
    ..CODE
};

const JAVASCRIPT: &str = "abstract any as async await boolean break case catch class const continue \
    debugger declare default delete do else enum export extends false finally for from function get if \
    implements import in instanceof interface keyof let namespace never new null number of private \
    protected public readonly return satisfies set static string super switch this throw true try type \
    typeof undefined unknown var void while with yield";

pub const LANGUAGES: [Language; 21] = [
    Language {
        files: "rs",
        keywords: "as async await break const continue crate dyn else enum extern false fn for if impl in \
            let loop match mod move mut pub ref return self Self static struct super trait true type union \
            unsafe use where while bool char f32 f64 i8 i16 i32 i64 i128 isize str u8 u16 u32 u64 u128 usize",
        ..CODE
    },
    Language {
        files: "py pyi",
        comments: &["#"],
        blocks: &[words("\"\"\"", "\"\"\""), words("'''", "'''")],
        keywords: "and as assert async await break case class continue def del elif else except False \
            finally for from global if import in is lambda match None nonlocal not or pass raise return \
            self True try while with yield",
        ..CODE
    },
    Language {
        files: "js jsx mjs cjs ts tsx mts cts",
        blocks: &[comment("/*", "*/"), words("`", "`")],
        keywords: JAVASCRIPT,
        ..CODE
    },
    Language {
        files: "lua",
        comments: &["--"],
        blocks: &[comment("--[[", "]]"), words("[[", "]]")],
        keywords: "and break do else elseif end false for function goto if in local nil not or repeat \
            return then true until while",
        ..CODE
    },
    Language {
        files: "c h cc cpp cxx hpp hh ino",
        keywords: "alignas alignof auto bool break case catch char class concept const consteval \
            constexpr continue co_await co_return co_yield decltype default delete do double else enum \
            explicit extern false final float for friend goto if inline int long mutable namespace new \
            noexcept nullptr NULL operator override private protected public register requires return \
            short signed sizeof static static_cast struct switch template this throw true try typedef \
            typename union unsigned using virtual void volatile while #include #define #if #ifdef \
            #ifndef #else #elif #endif #pragma #undef",
        ..CODE
    },
    Language {
        files: "java kt kts",
        blocks: &[comment("/*", "*/"), words("\"\"\"", "\"\"\"")],
        keywords: "abstract as assert boolean break by byte case catch char class companion const \
            constructor continue data default do double else enum extends false final finally float for \
            fun if implements import in init instanceof int interface internal is lateinit long native \
            new null object open override package private protected public record return sealed short \
            static super suspend switch synchronized this throw throws transient true try val var void \
            volatile when where while yield",
        ..CODE
    },
    Language {
        files: "cs",
        blocks: &[comment("/*", "*/"), words("\"\"\"", "\"\"\"")],
        keywords: "abstract as async await base bool break byte case catch char checked class const \
            continue decimal default delegate do double else enum event explicit extern false finally \
            fixed float for foreach get goto if implicit in init int interface internal is lock long \
            namespace new null object operator out override params private protected public readonly \
            record ref return sbyte sealed set short sizeof static string struct switch this throw true \
            try typeof uint ulong unchecked unsafe ushort using var virtual void volatile when where \
            while with yield",
        ..CODE
    },
    Language {
        files: "go",
        blocks: &[comment("/*", "*/"), words("`", "`")],
        keywords: "any bool break byte case chan const continue default defer else error fallthrough \
            false float32 float64 for func go goto if import int int8 int16 int32 int64 interface iota \
            make map new nil package range return rune select string struct switch true type uint uint8 \
            uint16 uint32 uint64 uintptr var",
        ..CODE
    },
    Language {
        files: "swift",
        blocks: &[comment("/*", "*/"), words("\"\"\"", "\"\"\"")],
        quotes: "\"",
        keywords: "actor any as associatedtype async await break case catch class continue default defer \
            deinit do else enum extension fallthrough false fileprivate for func guard if import in init \
            inout internal is lazy let nil open override private protocol public repeat rethrows return \
            self Self some static struct subscript super switch throw throws true try typealias var weak \
            where while",
        ..CODE
    },
    Language {
        files: "php",
        comments: &["//", "#"],
        keywords: "abstract and array as break callable case catch class clone const continue declare \
            default do echo else elseif empty enum extends false final finally fn for foreach function \
            global if implements include instanceof interface isset list match namespace new null or \
            print private protected public readonly require return self static string switch this throw \
            trait true try unset use var void while yield",
        ..CODE
    },
    Language {
        files: "rb Rakefile Gemfile",
        comments: &["#"],
        blocks: &[comment("=begin", "=end")],
        keywords: "alias and begin break case class def defined? do else elsif end ensure false for if in \
            module next nil not or private public redo require rescue retry return self super then true \
            undef unless until when while yield",
        ..CODE
    },
    Language {
        files: "sh bash zsh fish bashrc zshrc profile",
        comments: &["#"],
        blocks: &[],
        keywords: "case do done elif else esac exit export fi for function if in local return select \
            set shift source then trap unset until while",
        ..CODE
    },
    Language {
        files: "ps1 psm1",
        comments: &["#"],
        blocks: &[comment("<#", "#>")],
        keywords: "begin break catch class continue do else elseif end exit filter finally for foreach \
            function if in param process return switch throw trap try until using while",
        any_case: true,
        ..CODE
    },
    Language {
        files: "sql",
        comments: &["--"],
        keywords: "add all alter and as asc begin between by cascade case check column commit constraint \
            create cross default delete desc distinct drop else end exists false foreign from full group \
            having if in index inner insert integer into is join key left like limit not null offset on \
            or order outer primary real references returning right rollback select set table text then \
            true union unique update using values view when where with",
        any_case: true,
        ..CODE
    },
    Language {
        files: "css scss less",
        shape: Shape::Data,
        comments: &[],
        blocks: &[comment("/*", "*/")],
        keywords: "@media @import @font-face @keyframes @supports @layer @container !important auto \
            inherit initial none unset",
        ..CODE
    },
    Language { files: "json jsonl json5 jsonc", comments: &["//"], quotes: "\"", ..DATA },
    Language {
        files: "toml ini conf cfg properties env Cargo.lock",
        comments: &["#", ";"],
        ..DATA
    },
    Language { files: "yaml yml", keywords: "true false null yes no on off", ..DATA },
    Language {
        files: "Makefile makefile mk Dockerfile Containerfile",
        comments: &["#"],
        blocks: &[],
        keywords: "FROM RUN CMD COPY ADD ENV ARG WORKDIR EXPOSE ENTRYPOINT USER VOLUME LABEL AS include \
            ifeq ifneq ifdef ifndef else endif define endef .PHONY",
        ..CODE
    },
    Language {
        files: "html htm xml svg vue xhtml",
        shape: Shape::Markup,
        comments: &[],
        blocks: &[comment("<!--", "-->")],
        ..CODE
    },
    Language {
        files: "md markdown",
        shape: Shape::Markdown,
        comments: &[],
        blocks: &[words(FENCE, FENCE), comment("<!--", "-->")],
        quotes: "`",
        ..CODE
    },
];

impl Language {
    /// Decided by the name of the file.
    pub fn of_file(path: &str) -> Option<&'static Language> {
        let name = path.rsplit('/').next().unwrap_or_default();
        let ending = name.rsplit_once('.').map(|(_, ending)| ending.to_lowercase());
        let is_it = |known: &str| known == name || ending.as_deref() == Some(known);
        LANGUAGES.iter().find(|language| language.files.split(' ').any(is_it))
    }

    pub fn is_keyword(&self, word: &str) -> bool {
        let is_it =
            |known: &str| known == word || self.any_case && known.eq_ignore_ascii_case(word);
        self.keywords.split_ascii_whitespace().any(is_it)
    }
}
