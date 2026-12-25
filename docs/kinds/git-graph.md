# Git graphs

A `git-graph` shows a branching strategy, or the real history of a change.

| Kind | Elements | Composition |
|---|---|---|
| `git-graph` | `branch`, `commit` | One line per branch, time from left to right |

![GitFlow release cycle](../../examples/gitflow.svg)

```
git-graph "Release with a hotfix"

branch main [highlight]
commit main "Initial release" [tag: "1.0.0"]
branch develop [from: main]
commit develop "Add the search"
branch hotfix "hotfix/login" [from: main]
commit hotfix "Fix the login"
hotfix -> main [tag: "1.0.1"]
hotfix -> develop
develop -> main "Release" [tag: "1.1.0"]
```

| Statement | Meaning |
|---|---|
| `branch main` | The first branch |
| `branch develop [from: main]` | A branch that leaves the last commit of another one |
| `commit develop "Message" [tag: "1.0.0"]` | A commit. The message and the tag are optional |
| `develop -> main "Message" [tag: "1.1.0"]` | A merge commit, drawn as a hollow dot |

The order of the lines is the order of time. There is no current branch: each statement names its own. A branch shows its name
as it is written, and a text gives the real one when it holds other characters: `branch search "feature/search" [from: main]`.

The compiler refuses a history that git could not hold, or that the drawing could not tell: a merge that brings nothing new, a
tag given twice, a branch without a commit, or a branch that leaves another one before its first commit.

The first branch stays at the top, and the others are ordered to avoid crossings. The name of a branch stands above the start of its
line. A git graph has no `grid` and needs no lock file. Up to 30 commits, its texts stay readable on a page of 1200 pixels, as long
as the names of the branches are short.
