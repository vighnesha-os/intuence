# How people and Intuence Operating System work together

TASKS item 259, part 2. 2026-12-03, by an AI session. No person has reviewed it. It is for the people who will build the desktop, the installer and the tools of both editions.

**None of this exists yet:** there is no window system, no control and no installer. **No part of it has been tested with people.** It rests on published guidance and on the accepted decisions it names. **(A)** marks an assumption, and a whole section where it stands in the heading. It decides nothing that binds code; the questions at the end are for those who do.

## 1. Who uses it (A)

| Edition | The person | What they come for | So |
|---|---|---|---|
| Desktop | Somebody at their own computer, who does not know what a kernel is | Their own work: writing, pictures, talking to people | No task needs a word from inside the system |
| Desktop | A developer | Building an application for Intuence Operating System | The system's own applications are the examples: they use only what the developer can use (ADR-0011 T4) |
| Server | An administrator with a few servers, often tired and in a hurry, far from the machine | "Is it healthy? What changed? Put it right." | The first page answers those three, in that order |
| Server | Somebody with a hundred machines | The same setting everywhere | A signed document, and no script (ADR-0014 A2) |

People who cannot see the screen, hear it, use a pointer or read quickly are in every row, and so are people who read Telugu or Hindi first. They are not a group to be served later.

## 2. Nine principles, and what each one decides

| Principle | What it decides for you | It meets |
|---|---|---|
| **1. Nothing is lost by surprise** | If an action can be undone, do it and offer "Undo": no question. If not, name what will be lost, and put the action on the button. The button that destroys is never the one marked at first | §21; WCAG 3.3.4; Nielsen on confirmations |
| **2. Show only what is true** | A control that does nothing is not drawn. "Not supported" says what is missing. Progress counts finished work. A time is shown only if it comes from a measurement | §1; ADR-0015 |
| **3. Answer at once** | Within 0.1 s the press is seen. After 1 s, something shows that work goes on. After 10 s, how much is done, and a way to stop. So no application can hold up the screen, and every long call needs cancelling | §52; budget B14; Nielsen on response times |
| **4. Ask little, ask once** | Ask only if the answer changes something, the system cannot find it out, and no default is safe. One question a screen. An answer given is never asked again | §23 |
| **5. People give power, piece by piece** | Permission is asked when it is first used, by name, for one thing. "No" is an ordinary answer, and the application goes on. Everything given is listed in one place, and can be taken back there. An application never draws a field for the system's password: only the compositor does | §48, §52, §61 |
| **6. All of it by keyboard, all of it with a name** | A control that the keyboard cannot reach, or that has no name in the accessibility tree, is not finished. The focus is always visible. Nothing is said by colour, sound or movement alone | §50; WCAG 1.4.1, 2.1.1, 2.4.7, 4.1.2 |
| **7. No language is an afterthought** | No words inside code or pictures. A sentence is translated whole, never glued from parts. The layout follows the length of the text, not the other way round | §51 |
| **8. One thing, one name, one place** | The same control, word and order at the console, from another machine and in both editions. A command-line tool uses the same names | ADR-0014 S1, S4; ADR-0011 N2 |
| **9. There is always a way back** | Every screen can be left. An update that does not start properly gives way to the version before. Recovery can be reached by keyboard before anything else starts | §20, §64, §65 |

## 3. The first minutes

1. **Power on.** The name, and "Starting". No log. If it takes longer than 10 seconds, the step it is at. If it fails: what failed, then "Try again", "Start the version before" and "Recovery". The budget is 3 seconds from the loader's hand-over to the login (B16, a hypothesis).
2. **From the installation medium,** the first screen is the language, and the next ones are in it (section 4).
3. **After installing, Setup asks,** one question a screen: this computer's name, the time zone, your name and a password, the network, a first look for updates, and what may be shared. Each has a default or "Not now", except the name and password. Sharing starts switched off. No network and no online account are needed (§23). The password needs length, not symbols; people can look at what they typed; it is never changed by the calendar (NIST SP 800-63B-4).
4. **Then the desktop,** with one window open: "Write something", "Connect to a network", "Change how it looks or reads". Each does it at once. **The measure I propose: within ten minutes of the end of installing, a new person has written something, saved it and found it again (A).**
5. **On a server,** the desktop opens, after the login, at the overview: what runs, what needs attention, what changed. Useful here means that a service runs and another machine can reach it. Managing it from afar stays off until somebody turns it on (deny by default, §1).

## 4. The guided installer, screen by screen (A)

The line "Nothing on this computer has been changed" stays on every screen until screen 6 is accepted, and "Back" works until then.

| | Screen | What it says and asks |
|---|---|---|
| 1 | **Language and keyboard** | The languages, each in its own letters: English, हिन्दी, తెలుగు. The keyboard, with a box to try it in. Larger text and stronger contrast, on the same screen. Setup asks none of these again |
| 2 | **Before you start** | "This puts Intuence Operating System on a disk in this computer. Keep the power connected. If the disk holds files you need, copy them to another disk first." Whether a machine outside the hardware scope is warned or refused is the owner's, at M9 (ADR-0009 A3) |
| 3 | **Which disk** | Each disk by maker, size, where it is, and the names on it: "1 TB, inside this computer. 3 partitions: Photos, Work, System". What it cannot read, it says, and treats as full. The medium itself is not offered, and no disk is chosen in advance |
| 4 | **How much of it** | "The whole disk. Everything on it is erased", or "Only the empty part, 200 GB. The rest is not touched" (question 1) |
| 5 | **Protect your files** | "With this on, nobody who takes the disk can read it without your password." On by default. Then the recovery key, to write down or save on another disk: "If you lose both the password and this key, your files are gone. We cannot open them either." The person types its last part back (A). What is encrypted, how, and whether this password is also the login's, wait for the storage-encryption ADR (§59) |
| 6 | **Check, then install** | The last warning, below |
| 7 | **Installing** | The steps by name, each ticked when it has ended and been checked. "Stop" says what stopping now leaves on the disk |
| 8 | **Let this computer trust Intuence Operating System** | The way to Secure Boot with our own keys (ADR-0002, Amendment 1): what the person will see in the computer's own start-up settings, step by step, and how to undo it. "Later" is allowed. Where Secure Boot is already on with other keys, the medium does not start at all, so this guide must also exist outside the installer |
| 9 | **Finished** | "Intuence Operating System is installed, and what was written was read back and checked. Take out the medium, then restart." |

**The last warning** names the disk, what is on it and the result. The focus starts on "Go back", and the second button works only after the box is ticked:

> **Everything on this disk will be erased**
> 1 TB disk, inside this computer. 3 partitions: Photos, Work, System
> This cannot be undone. Intuence Operating System makes no copy.
> ☐ I have copied everything I need from this disk
> [ Go back ]   [ Erase this disk and install ]

**If it fails,** the screen says what was being done, what state the disk is in, and what can be done now. **With nobody there** (a signed document, ADR-0014 A2), the same checks run in the same order, and the document must name the disk. I recommend that it erases nothing if the name fits no disk or two.

## 5. Keyboard, accessibility and languages, from the first screen

- **Keyboard:** Tab and Shift+Tab move between controls and the arrows move inside one. Enter presses the marked button, Space ticks, and Escape goes back. One key, the same on every screen and at the login, opens the choices for seeing, hearing and typing.
- **Measure:** WCAG 2.2 at level AA, read for software with W3C's WCAG2ICT: contrast of 4.5 to 1, text to 200% with nothing lost, targets of at least 24 by 24 units, and nothing that flashes more than three times a second. Movement can be turned off. WCAG2ICT says itself that this does not cover every need.
- **Hindi and Telugu are built with English, not after it.** What a reader sees as one letter can be several characters, and Unicode's older rules split it wrongly. So the cursor, the delete key and line breaks go by what the reader sees, and a person who reads the language checks it. Numbers follow the place: 12,34,000 in India.
- **Typing:** each language has a layout of its own, beside a Latin one. Every password field shows the layout in use, and the screen that unlocks the disk offers the one the password was made with, or people lock themselves out.
- **Translations** made by an AI say so until somebody who speaks the language has read them.

## 6. How messages are worded (the examples: A)

**What happened. What it means for you. What you can do.** In that order, in short sentences, with names and figures. A technical name comes last, for searching. No blame and no jokes, and no "please", "sorry" or "invalid": they do not help (GOV.UK). A question's buttons say what they do, never "Yes" or "OK".

| When | Instead of | Say |
|---|---|---|
| No room to save | "Write error 28" | "There is no room to save Report. It needs 2 MB, and 1 MB is free. Your changes are still open. [Save somewhere else] [Make room]" |
| An application asks | "Allow access?" | "Notes wants to use the microphone. You will see a sign while it listens. [Allow while Notes is open] [Do not allow]" |
| An update is ready | "Restart now!" | "Version 1.2 is ready. It starts at your next restart. If it does not start properly, this version comes back by itself. [Restart now] [Later]" |
| Not supported | A grey button | "This printer prints in black only here. Its driver cannot do colour yet." |
| A file's name and contents disagree | "Invalid file format" | "Photo.jpg was not opened. Its name says it is a picture, but it is a program. If you did not expect a program, delete it. You can also give it its right name, which does not open it. [Close] [Rename it to Photo.program]" |
| A server's service fails | "Service terminated unexpectedly" | "Files has stopped, and nobody can reach the shared folders. It stopped 3 times since 14:02, each time after disk 2 failed to read. [Look at disk 2] [Start Files again]" |

**File types** (added on 2026-12-04; owner items 461 to 463; ADR-0001 Amendment 1, N4 and N7; not built, and not tried with people):

- **A person knows a file by its type's name, in their own language, and an icon:** "Picture", "Program", "Installer". The name is always there, because an icon alone says nothing to some people.
- **Programs, libraries, installers, applications and driver packages always show their real extension too:** today `.program`, `.shlib`, `.installer`, `.sealedapp` and `.drvpkg`. The extension is drawn apart from the name, after it, as a text of its own. Nothing in the name can move it, cover it or shorten it, and a long name is cut before it. For these five the type's name is the system's own, whatever icon the file brings (A). A screen reader says name, type and extension as three things (A).
- **If the name and the contents disagree, the file is not opened,** and no button opens it anyway. The message is in the table above.
- **Renaming a file never opens it.** Opening is a separate act, on a file that is by then shown as what it is.
- **The new extensions come with the rename,** all at once (item 462 (4)). Until then every page and message uses today's, this one too.

## 7. Questions, with what I recommend

**Answered on 2026-12-03 by the Founder session (owner item 457):** yes to all six. On question 3, a person who cannot see can install Intuence Operating System alone, as a condition of the first public release with an installer.

1. **May the first installer share a disk with another system?** It may use a whole disk or empty space, and never shrinks another system's part: that is where a mistake costs most.
2. **Try it without installing?** Not in the first installer. It is a second way to start, with its own tests. Leave room for it on screen 2.
3. **Who reads the first screens aloud?** Sound is planned for M10, after the installer (M9). So a person who cannot see could not install Intuence Operating System alone. Plan simple sound and speech with the installer, or say this limit openly in each release until then.
4. **Is WCAG 2.2 AA our measure?** Yes, as part of M8's exit tests for controls.
5. **English, Hindi and Telugu in full at the first release?** Yes, each read by somebody who speaks it.
6. **People to try it with.** Before screens 1 to 9 are coded, five or so people walk through them on paper, Hindi and Telugu readers among them, and the warning on screen 6 is tried with and without its box. Finding people is the owner's.

## 8. Sources, all read on 2026-12-03

- W3C: [WCAG 2.2](https://www.w3.org/TR/WCAG22/) (2024-12-12); [WCAG2ICT](https://www.w3.org/TR/wcag2ict-22/) (Group Note, 2025-12-11); [Indic Layout Requirements](https://www.w3.org/TR/ilreq/) (Working Draft, 2020-05-29); [Devanagari Gap Analysis](https://www.w3.org/TR/deva-gap/) (draft, 2025-05-31). I found no such page for Telugu: that part is inferred from the Indic one.
- Nielsen Norman Group: [response times](https://www.nngroup.com/articles/response-times-3-important-limits/) (1993, updated 2014); [confirmations](https://www.nngroup.com/articles/confirmation-dialog/) (2018, reviewed 2026); [ten heuristics](https://www.nngroup.com/articles/ten-usability-heuristics/) (1994, reviewed 2024).
- [NIST SP 800-63B-4](https://pages.nist.gov/800-63-4/sp800-63b.html) (August 2025), written for services' logins and used here as a guide.
- GOV.UK Design System, [error messages](https://design-system.service.gov.uk/components/error-message/): its advice on words, not its screens.

No other system's installer, desktop, wording or icons were looked at or copied (§3).
