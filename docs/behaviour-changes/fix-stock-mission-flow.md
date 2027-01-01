# PR #3014: Missions convert behind the loading screen; stock mission lists and direct start

Evidence grade: read from the executable, static, for what the originals do (Armada I, Armada II,
Fleet Operations 4 and Roots; Fleet Operations 3.x its hook only); the Armada I, Armada II and Roots
mission lists were also seen on the running originals. Where STA64's own parts changed without an
original to follow, the row says so.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| when missions are converted | all whose missions are compiled | all missions at once, by itself the first time Single Player was shown (base game) and from buttons on the mission list | the mission the player starts, as the first stage of its loading screen; a converted mission is checked against the install and the converter at every start | players expect to wait behind a loading screen, not to run a step by hand (not the originals': they need no conversion) |
| conversion buttons and status line on the mission list | all | Prepare missions / Convert again / Replace edited scripts / Cancel, a progress line and a result line | none | as above |
| a mission that waits for its conversion | all | shown "(cannot run yet)" with a reason, not startable | listed and started like any other | as above |
| a failed conversion | all | a line under the mission list | a notice naming the mission with one plain sentence (the detail goes to the log), the loading screen taken down, the mission list kept; a mission that has a script from an earlier conversion starts with that one, and the log says so | there is no status line any more |
| replacing a script the player edited | all | a button on the mission list | delete the file, or the converter's command line | the button went with the others |
| marks after a mission's name | stock looks | "(won)", "(locked)", "(cannot run yet)", "(edited)", "(experimental)", and a number before the name | the name only | the originals draw the name only |
| "(experimental)" and "(edited)" marks, the "Experimental: converted ..." sentence | STA64's own look | shown | not shown (an edited script is still named in the mission's details) | a converted mission is a mission like any other |
| missions not reached yet | stock looks | a row marked "(locked)" | no row | the originals hide those rows |
| mission details (overview, name, briefing paragraph, reasons) | stock looks | drawn inside the list window | not drawn | the originals' list windows draw a heading, the rows and two buttons |
| briefing and objectives on the loading screen | stock looks | shown where the install has no loading picture (Armada I) | not shown | they belong to STA64's own look |
| mission list rows and buttons | stock looks | STA64's list widget and kit buttons arranged in the window | the window's own row buttons at the original's places, pitch and pictures; confirmation and Cancel at the original's places | the originals' dialog definitions; Roots: measured on the running original |
| Escape / Enter on the mission list | stock looks | no effect | Cancel / the confirmation | the original dialog's default buttons (Armada II); assumed alike for Armada I |
| debrief "Next mission" / "Retry" | stock looks | opened STA64's briefing screen | starts the mission | a stock look has no briefing screen: the list starts missions itself |
| deployment screen (briefing panel, tips, cinematic, Enter Battle, deployment options, arrival) | stock looks, campaign missions and Instant Action | shown after the load; the match waited for Enter Battle | not shown; the match starts when the loading screen is done | every original starts a loaded game by itself after its loading screen's fixed hold |
| `deployment_cinematics`, `deployment_auto_entry`, `deployment_arrival` | stock looks | applied | no effect | they belong to the deployment screen |
