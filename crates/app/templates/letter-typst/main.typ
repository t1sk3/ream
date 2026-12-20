#let sender = "@AUTHOR@"
#let subject = "What this letter is about"

#set document(title: subject, author: sender)
#set text(lang: "@LANG@", region: "@REGION@", size: 11pt)
#set page(paper: "a4", margin: 2.5cm)
#set par(justify: true, spacing: 1.2em)

#align(right)[
  #strong(sender) \
  Your Street 1 \
  1234 AB Your City
]

#v(1cm)

Name of the Recipient \
Their Street 2 \
5678 CD Their City

#v(1cm)

#datetime.today().display("[day padding:none] [month repr:long] [year]")

#v(0.5cm)

#strong(subject)

Dear Sir or Madam,

Say why you are writing in the first paragraph.

Give the details in the next one, and end with what you would like to happen.

Yours faithfully,

#v(1.5cm)

#sender
