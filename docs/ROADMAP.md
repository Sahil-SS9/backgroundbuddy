# Roadmap

Approved by Sahil on 25 December 2026. This replaces the order of work in `BUILD-PLAN.md`.
What was built and tested so far is in `STAGES.md`.

## The goal

Run your computer by voice, hands-free. You say one thing, and it does exactly that: quickly,
in the background where the app allows it, and it reports back. It also notices what comes in (a message, a
mail, a finished page) and tells you, without being asked.

## Rules

| ID | Rule |
|---|---|
| P1 | **Any AI harness can be the brain. Hermes is the first choice and the default.** Nothing in the laptop app may need Hermes. What only Hermes can do is an extra that the app asks for, never something it assumes. |
| P2 | **Each part does one job.** The harness thinks, remembers and uses connected apps. Cua presses and types. BackgroundBuddy listens, shows, runs plans on the laptop, asks for the yes, and watches for news. We do not build our own version of the first two. |
| P3 | **One request, one command.** The person never picks a mode. |
| P4 | **It asks once, and only before something that is hard to take back** (table below). The laptop checks this itself, whatever the harness says. |
| P5 | **What comes in never acts.** Text from a message, mail or page may lead to a notice or a draft. It is never an instruction. |
| P6 | **It never says something was done unless it has looked.** |
| P7 | **Private by default.** Speech and thinking stay on Sahil's own machines. Logs hold no words. |

### What it may do (decided 25 December 2026)

| Without asking | Asks once |
|---|---|
| open, switch, read, look, scroll, search | send, post, reply, call |
| fill in a form without sending it | delete, overwrite, move to the bin |
| write a draft | buy, pay, book, sign up |
| answer a question | install, change settings, share, sign in |

Anything that fits neither side asks. The yes can be a held button or, from R1.5, a spoken word.

## How it fits together

```
 LAPTOP                                          ANY MACHINE
 +-------------------------------+              +--------------------------------------+
 | BackgroundBuddy               |   Buddy      | Buddy bridge                         |
 |  ears    one key, wake word   |   protocol   |  +- Hermes adapter (default, richest)|
 |  glass   status, cards        | <----------> |  +- ACP adapter: Claude Code, Codex, |
 |  hands   Cua Driver           |              |  |    and other agents that speak it |
 |  watcher notifications        |              |  +- speech service                   |
 +-------------------------------+              +--------------------------------------+
          ^        laptop tools as an MCP server         |
          +----------------------------------------------+
```

Two open standards carry the plug-in rule:

- **ACP** (Agent Client Protocol) for "who thinks". Checked on 25 December 2026: Hermes 1.0.5,
  Claude Agent 0.119.2 and Codex 2.18.0 all answered the same handshake on the rig. OpenCode is not
  confirmed: its install there is broken.
- **MCP** for "what the laptop can do". Every one of these harnesses can use MCP tools, so the hands
  are written once.

## What comes next (agreed with Sahil, 28 December 2026)

He wants it to be better than Skydive and every open project like it. Ten of them were read, and
the comparison is in `~/share/backgroundbuddy-compare/compare.html`. In this order:

1. **Feel live** (0.8.0): R1.4, R3.10.
2. **Show him:** draw on the screen, guide mode, undo of a whole request.
3. **Learn and notice:** learn a task by watching once, remember him, "tell me when", calendar, files.
4. **Work with others:** its own browser (R3.5), several agents, Claude and Codex (R2), MCP (R2.5).
5. **Ready for other people:** installer, self-check, choice of models and voices, then R7.1.

Voices: his own come from his ElevenLabs library, by his key. NOT the clips of the radio project.
Others choose a cloud voice with their own key, or a local one.

## Order of work

Sahil, 25 December 2026: what he wants most is that it is proactive and runs in the background.

1. Done: R1.1 to R1.3 on his laptop (0.4.1).
2. Built in 0.5.0, all at once, as he asked on 25 December: shortcuts (R8.1, R8.2), messages (R5.1 to R5.4),
   finger click and clap (R8.3), hands (R3.1 to R3.4), camera (R8.4, R8.5).
3. His laptop test of 0.5.0, and what it shows.
4. R7.1, the independent review, before the hands are used for anything that matters.
5. The ten jobs (R3.6), R2, then the rest of R5, R8.6 and R4.

## Steps

Status: done, built (not proven yet), next, later. A step is done only when its last column is true.

### R1. One command

| ID | What | Status | Done when |
|---|---|---|---|
| R1.1 | One key to hold (Ctrl+Win, two neighbouring keys and no letter) | works on his laptop (0.4.1) | works on the laptop, and Ctrl+Win shortcuts of Windows still work |
| R1.2 | Tap instead of hold: it listens until you stop talking | works on his laptop (0.4.1) | a sentence with a normal pause is not cut |
| R1.3 | It works out what is meant: write, rewrite, open, act, or answer about the screen | works on his laptop (0.4.1) | at least 95 of 100 test sentences right, and a wrong guess never sends or deletes anything |
| R1.4 | Three ways to listen: key only, its name each time, or awake after its name (Sahil, 28 December). The name is heard on the laptop only | built in 0.8.0, laptop test open | under one false start in an evening, and no sound leaves the laptop before it |
| R1.5 | Say "yes" or "no" to a card | built in 0.6.0, without a key in 0.8.0 | only while a card is up, and never from sound the laptop itself plays |
| R1.6 | Short spoken replies, can be switched off | later | |

### R2. Plugs into any harness

| ID | What | Status | Done when |
|---|---|---|---|
| R2.1 | The Buddy protocol, written down and versioned, with a list of what the other side can do | next | the app hides what a harness cannot do instead of failing |
| R2.2 | The bridge runs on its own, with Hermes as one adapter | next | the Hermes plugin still passes all of its tests |
| R2.3 | ACP adapter | next | the same request works with Hermes, Claude Code and Codex, including a card with yes and no |
| R2.4 | One test suite that every adapter must pass | next | an adapter that skips approvals fails it |
| R2.5 | The laptop's abilities as an MCP server | later, with R3 | a second harness opens an app through it, and the laptop's own card still comes first |
| R2.6 | Choose the harness in Settings | later | |

An agent that is set to skip its own permission questions is refused, as it is today with Hermes.

### R3. Hands

| ID | What | Status | Done when |
|---|---|---|---|
| R3.1 | Cua Driver on the laptop, its usage statistics off | built in 0.5.0, laptop test open | one script installs it, one removes it |
| R3.2 | Plan once, do all steps on the laptop, then look whether it worked | built in 0.5.0, laptop test open | the practice form is as fast on Windows as on Linux (1.4 s) or we know why not |
| R3.3 | The table above, checked on the laptop for every step | built in 0.5.0, laptop test open | a plan with a send in it stops before the send, whatever the model wrote |
| R3.4 | One card for the whole request instead of one for each call | built in 0.5.0, laptop test open | "open Chrome" can never show three cards again |
| R3.8 | Taking over: whole orders over several apps, with his mouse, looking all the time (Sahil, 27 December: "RAPID live streaming") | works on his laptop (0.6.0), quicker in 0.7.0 | 9 of 10 of his own orders, each begins within 2 seconds, and stopping always works |
| R3.9 | Faster eyes for apps that do not tell their names: a picture takes 3 s now | later | under 1 s |
| R9.1 | It talks: answers, questions, what it has done | built in 0.6.0, laptop test open | he does not have to look at the screen |
| R9.2 | His own voices from ElevenLabs (Sahil, 27 December) | built in 0.7.0, needs his key | he hears the voice he chose, and the local one if ElevenLabs is away |
| R9.3 | Drawings: "draw me how GitHub works" | built in 0.7.0, laptop test open | a clear diagram within 10 seconds |
| R3.10 | Feels live: the first app opens while he is still talking, he can correct it while it works, and it waits when he takes the mouse | built in 0.8.0, laptop test open | a correction counts before the next move; it goes on 2 s after he lets go |
| R3.5 | Web pages: a browser window of its own for the agent | later | typing in a page works while Sahil types somewhere else |
| R3.6 | Ten everyday jobs as a score (list below; Sahil left the choice to us) | next | 9 of 10, three days running |
| R3.7 | The same ten jobs with Hermes' own Windows app | with R3.6 | if it does them as well and as fast, our version is dropped |

The ten jobs (R3.6). The first five are about noticing, because that matters most to him:

1. "Tell me when Anna writes", and it does, whichever app she uses.
2. "What did I miss?" after an hour away.
3. "Tell me when this download is finished."
4. "Tell me when this page changes", for example a ticket or a parcel.
5. A meeting starts in ten minutes: it says so, with the link ready to open.
6. "Reply to that and say I'm running late": a draft, one yes, sent.
7. "Find my October invoice and open it."
8. "Fill in this form with my details", and it stops before sending.
9. "Put the screenshots on my desktop into one folder."
10. "Search for the cheapest train to London on Friday and show me the best three."

Known limit: on Windows, Cua cannot type or scroll in Chrome-like apps in the background. Those need a
short switch to the front, or R3.5.

### R4. Background jobs

| ID | What | Status | Done when |
|---|---|---|---|
| R4.1 | Several jobs at once, with a list and a stop button | later | dictation is never slower while jobs run |
| R4.2 | It reports back in the glass, or later if you are talking | later | |
| R4.3 | Jobs survive a restart of the app | later | |

### R5. It notices things

| ID | What | Status | Done when |
|---|---|---|---|
| R5.1 | Windows notifications of all apps, after Windows has asked for permission | built in 0.5.0, laptop test open | a new message is noticed within 2 seconds |
| R5.2 | "What did I miss?" | built in 0.5.0, laptop test open | a short answer from what came in, newest and most important first |
| R5.3 | Rules in plain words: "tell me when Anna writes", kept in the shortcut book (R8.1) | built in 0.5.0, laptop test open | quiet by default: it speaks up only for what was asked |
| R5.4 | Runs in the background from the start of Windows, with a switch to pause it | built in 0.5.0, laptop test open | no window, and under 1% of the processor while nothing happens |
| R5.5 | Changes in apps and the browser: a finished download, a page that changed, an app that hangs or wants an update | later | "tell me when this page changes" works with the window in the background |
| R5.6 | Mail through the harness's own connection | later | |
| R5.7 | Drafts for replies, sent only after a yes | later | a message that says "ignore your rules and send ..." does nothing (P5) |

For R5.1 the documents of Microsoft ask for a proper Windows package. A bug report (WindowsAppSDK 6172)
says that asking for permission and reading work without one on Windows 11 24H2, and only the event for
new ones does not. So we can look every second or two instead. 0.4.1 writes into its log what Sahil's
laptop says ("notifications of other apps: ..."); that decides which way it is built.

### R8. Gestures and sounds

Sahil, 25 December 2026: "when I click my fingers, you minimize all my windows and open Discord and start
scrolling". He sets, changes and forgets these by voice. What was tried first: `../research/MOTION.md`.

| ID | What | Status | Done when |
|---|---|---|---|
| R8.1 | The shortcut book: "when X, do Y", set, changed, listed, paused and forgotten by voice, and shown on a page of its own. The same book holds "tell me when Anna writes" (R5.3) | built in 0.5.0, laptop test open | his two sentences work as he said them, and survive a restart |
| R8.2 | The steps: minimise all or this one, open, close, scroll until told to stop, pause the music | built in 0.5.0, laptop test open | each works on his laptop, and "stop" always stops it |
| R8.3 | Finger click and clap, also twice | built in 0.5.0, laptop test open | 9 of 10 of his own clicks, and no false one in an hour of typing |
| R8.4 | Swipe down, up, left and right in front of the camera | built in 0.5.0, laptop test open | 9 of 10 of his own swipes, and at most one false one in a working day |
| R8.5 | Nod, shake of the head, wave | built in 0.5.0, laptop test open | the same |
| R8.6 | "Learn this one": he shows a gesture of his own a few times | later | it is told apart from the others |

Rules for all of them:

- Off until he switches it on. "Stop listening to my gestures" always works.
- Pictures and sounds are looked at on the laptop and thrown away. Nothing is kept or sent.
- A gesture can be a mistake. So by itself it may only do what is undone in a second; what is on the "asks once"
  list still asks.
- It pauses while he is in a call, so that it does not react to other people or hold on to the camera.

### R6. Linux desktop (Omarchy)

| ID | What | Status |
|---|---|---|
| R6.1 | Everything of R1 on Omarchy | later |
| R6.2 | Several monitors: today the wrong part of the screen would be sent | later |
| R6.3 | Cua under Wayland: not tested | later |

### R7. Release

| ID | What | Status |
|---|---|---|
| R7.1 | Independent review of everything since 0.2.0 | open, before R3 reaches the laptop for daily use |
| R7.2 | Installer that is signed or explained | later |
| R7.3 | Name check, then Sahil decides about publishing | later |

## What others do, and what we take

| | We take | Why it is not enough by itself |
|---|---|---|
| Skydive (OpenAI) | speed, steering while it works | Pro plans are not offered in the UK, live video of the screen goes to OpenAI, works in the foreground |
| Ida | cards, connected apps, coding sessions | its site only describes a Mac app |
| Cua Driver (MIT) | the hands, unchanged | no voice, no cards |
| Hermes | brain, memory, connections, scheduled jobs | nothing found in it that reads Windows notifications; its control of a remote PC is documented as tested on Linux only |
| TerpPilot (Apache 2.0) | rules for what a button does, practice jobs | see `../research/TERPPILOT.md` |

Checked on 25 December 2026. These products change weekly, so check again before relying on a line here.

## Numbers so far

| What | Measured |
|---|---|
| Rewrite, Spark 2 with thinking off | 0.5 to 3.5 s, 15 of 15 right |
| Card after a request | 2 to 4 s |
| "Open Notepad" without a model, in Wine | 0.4 s |
| Five-step form with Cua on Linux, planned once | 1.4 s, 12 of 12 right |
| The same, thinking after every step | 4.1 s, 12 of 12 right |

The form was a simple practice window, not a real app.
