export const parts = {
  shell: ["Enclosure", "The shell guides the computer and battery sled along a pair of internal rails."],
  cap: ["Base cap", "Two screws hold the stack in place. The cap comes off first."],
  antenna: ["Antenna", "The aerial unscrews from the jack without disturbing the radio."],
  screen: ["E-paper", "The 296 × 128 display keeps its last image when the computer sleeps."],
  board: ["Mainboard", "Runs the library, connects to Wi-Fi and reads your microSD card."],
  sdCard: ["microSD", "A removable library you can exchange without replacing the computer."],
  sdLid: ["Card retainer", "A hinged cover locks the microSD card against the reader."],
  lora: ["LoRa radio", "The radio connects to the external antenna through a short cable."],
  radioClips: ["Radio clips", "A pair of clips on each side holds the radio above its contacts."],
  radioPort: ["Radio contacts", "Spring contacts connect the radio to the mainboard."],
  displayPort: ["Display contacts", "These contacts meet the display as the stack slides into the shell."],
  jack: ["Antenna jack", "Holds the antenna connection in the shell."],
  coax: ["Antenna lead", "A short coaxial cable links the radio to the antenna jack."],
  sled: [
    "Battery sled",
    "Each removable sled carries three 21700 cells. A second sled needs a longer enclosure.",
  ],
  cover: ["Side panel", "The side panel holds the cells inside the removable sled."],
  contacts: ["Sled contacts", "These spring contacts link the sled to the computer above it."],
  power: ["USB-C base", "Powers the computer over USB-C. This prototype does not charge cells."],
  extra: [
    "Second sled",
    "Three additional cells in a second removable sled. The standard case fits one sled.",
  ],
};
for (const [i, name] of ["Left", "Centre", "Right"].entries())
  parts[`cell${i + 1}`] = [`${name} cell`, "One of three cylindrical 21700 cells in the sled."];
export const faces = {
  ready: "Library",
  sleep: "Overnight",
  access: "Wi-Fi",
  mail: "Inbox",
  index: "Indexing",
  low: "Low power",
};
