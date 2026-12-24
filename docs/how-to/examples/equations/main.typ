#set page(paper: "a4", margin: 2cm)

A rotation by an angle $theta$ is the matrix

#math.equation(block: true, numbering: "(1)", $ R = mat(cos theta, -sin theta; sin theta, cos theta) $) <eq:rotation>

Turning twice by $theta$ is one turn by $2 theta$, as @eq:rotation shows:

$
  R^2 &= mat(cos^2 theta - sin^2 theta, -2 sin theta cos theta; 2 sin theta cos theta, cos^2 theta - sin^2 theta) \
    &= mat(cos 2 theta, -sin 2 theta; sin 2 theta, cos 2 theta)
$
