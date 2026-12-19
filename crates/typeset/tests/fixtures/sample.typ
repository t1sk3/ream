#set heading(numbering: "1.")
#set page(width: 14cm, height: auto)

= Mathematics <math>
Inline $e^(i pi) + 1 = 0$ and display:
$ integral_(-oo)^oo e^(-x^2) dif x = sqrt(pi) quad A = mat(1, 2; 3, 4) $

= Table and figure
See @math. Accents: é ü ø ł.
#table(columns: 3, [Name], [A], [B], [One], [1.0], [*2.5*])
#rect(width: 4cm, height: 1.5cm, fill: gradient.linear(blue, red))
#circle(radius: 0.6cm, fill: green.transparentize(50%))
