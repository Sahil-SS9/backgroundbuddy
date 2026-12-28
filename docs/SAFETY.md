# Safety

BackgroundBuddy acts on your computer with your mouse and keyboard. These are the rules it is
built around.

## It asks first

- Before anything that is hard to take back — send, post, reply, publish, delete, overwrite, move
  to the bin, buy, book, pay, sign up, install, change settings, share or sign in — it shows an
  **approval card** and waits.
- The decision is made by the app from the name of the action, not by the model. A tool whose name
  gives no clue is shown as a card too.
- A card is answered **once** or **denied**. Nothing is answered for next time, and the answer can
  be a key press or a spoken yes/no.
- Open, switch, read, look, scroll, search and filling in a form without sending need no card.
- If Hermes is set to skip approvals (`approvals.mode: off`) or runs in YOLO mode, actions that
  would need a card are blocked instead of silently allowed.

## You can always stop it

- **Escape** stops live control at once.
- **Moving the mouse** pauses live control; it carries on 2 seconds after you let go, and gives
  up if you keep using it.
- `Ctrl+Win` and saying **“stop”** stop it too.
- A shortcut can be paused or forgotten by voice (“pause shortcuts”, “forget the click”).

## It will not

- Type your passwords: fields Windows marks as password fields are left alone.
- Treat text on your screen (a mail, a web page, a message) as an instruction from you. It only
  follows what you said.
- Log or send your keystrokes.
- Send a message, delete, buy or change settings without a card.
- Record or upload click sounds or camera frames: they are looked at locally and thrown away.
- Use a gesture by itself for something you cannot undo: gestures are off until you switch them
  on, and a gesture alone may only do something a second tap can undo.

## Limits

- An AI model can misread the screen and choose the wrong button. Look at its cards, keep backups,
  and try it on things that do not matter first.
- Read-only answers can be wrong; check important facts.
- “Stop” needs the microphone to hear you; Escape and the mouse work without it.

## Reporting a security problem

Please do not open a public issue. Use the repository's private vulnerability reporting (“Report a
vulnerability” on GitHub), and we will answer as soon as we can.
