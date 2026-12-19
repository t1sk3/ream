; Adapted from the query in codebook-tree-sitter-typst, with the capture names
; that the editor theme knows.

(call
  item: (ident) @function)
(call
  item: (field field: (ident) @function))
(tagged field: (ident) @tag)
(field field: (ident) @tag)
(comment) @comment

; CONTROL
(let "let" @keyword)
(branch ["if" "else"] @keyword)
(while "while" @keyword)
(for ["for" "in"] @keyword)
(import "import" @keyword)
(as "as" @keyword)
(include "include" @keyword)
(show "show" @keyword)
(set "set" @keyword)
(return "return" @keyword)
(flow ["break" "continue"] @keyword)

; OPERATOR
(in ["in" "not"] @keyword)
(context "context" @keyword)
(and "and" @keyword)
(or "or" @keyword)
(not "not" @keyword)
(sign ["+" "-"] @operator)
(add "+" @operator)
(sub "-" @operator)
(mul "*" @operator)
(div "/" @operator)
(cmp ["==" "<=" ">=" "!=" "<" ">"] @operator)
(fraction "/" @operator)
(fac "!" @operator)
(attach ["^" "_"] @operator)
(wildcard) @operator

; VALUE
(raw_blck "```" @operator) @text.literal
(raw_span "`" @operator) @text.literal
(raw_blck lang: (ident) @tag)
(label) @tag
(ref) @tag
(number) @number
(string) @string
(content ["[" "]"] @operator)
(bool) @boolean
(none) @constant
(auto) @constant
(ident) @variable

; MARKUP
(item "-" @punctuation.list_marker)
(term ["/" ":"] @punctuation.list_marker)
(heading "=" @punctuation.special) @title
(heading "==" @punctuation.special) @title
(heading "===" @punctuation.special) @title
(heading "====" @punctuation.special) @title
(heading "=====" @punctuation.special) @title
(heading "======" @punctuation.special) @title
(url) @tag
(emph) @emphasis
(strong) @emphasis.strong
(symbol) @constant
(shorthand) @constant
(quote) @string
(align) @operator
(letter) @constant
(linebreak) @constant

(math "$" @operator)
"#" @operator
"end" @operator

(escape) @string.escape
["(" ")" "{" "}"] @punctuation.bracket
["," ";" ".." ":" "sep"] @punctuation.delimiter
"assign" @punctuation
(field "." @punctuation)
