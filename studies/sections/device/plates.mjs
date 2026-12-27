import {faceWave} from '../hardware/next/wave.mjs';

// Front elevation, with a 296:128 aperture for the Workbench framebuffer.
export const face = `<svg viewBox="0 0 240 420" aria-hidden="true" fill="none" stroke="currentColor" stroke-linejoin="round">
  <defs>
    <pattern id="grain" patternUnits="userSpaceOnUse" width="3" height="3" patternTransform="rotate(35)"><path d="M0 0V3" opacity=".34"/></pattern>
    <pattern id="knurl" patternUnits="userSpaceOnUse" width="2.5" height="3"><path d="M0 0V3"/></pattern>
    <linearGradient id="edge"><stop stop-color="currentColor" stop-opacity=".2"/><stop offset=".09" stop-color="#fff" stop-opacity=".32"/><stop offset=".23" stop-color="#fff" stop-opacity=".05"/><stop offset=".85" stop-color="currentColor" stop-opacity="0"/><stop offset="1" stop-color="currentColor" stop-opacity=".18"/></linearGradient>
    <path id="body" d="M12 403l2-287q1-19 21-22l14-2h44l14 3h105q16 1 16 23l1 285q0 11-11 11H23q-11 0-11-11Z"/>
    <clipPath id="cut"><use href="#body"/></clipPath>
    <path id="rib" d="M128 284q-2-8 10-9h56q11 0 10 9t-10 9h-56q-10 0-10-9Z"/>
  </defs>
  <g stroke-width="1.15">
    <path fill="var(--paper)" d="M51 80V67l2-3 1-57q12-6 23 0l1 57 2 3v13z"/>
    <path fill="url(#grain)" d="M51 80V67l2-3 1-57q12-6 23 0l1 57 2 3v13z"/>
    <ellipse cx="65.5" cy="7" rx="11.5" ry="2.3"/><path d="M57 10l-1 53m18-53 1 53M53 64h25M51 67h29M51 71h29M51 74h29"/>
    <path d="M53 80h25v11H53z" fill="url(#knurl)"/><path d="M48 94v-3h34v3"/>
    <use href="#body" fill="var(--trim)"/>
    <g clip-path="url(#cut)" stroke="none">
      <path fill="var(--shell)" d="${faceWave}"/>
      <use href="#body" fill="url(#edge)"/>
      <path fill="url(#grain)" d="M223 95h7v307H12V115h7v280h201z"/>
    </g>
    <path d="M18 397l2-278q0-17 20-20h52l14 3h100q15 0 15 18l2 277" opacity=".48"/>
    <path d="M32 160q0-16 10-14v149q-10 9-10-13z" fill="url(#grain)"/><path d="M37 148v147m91-10h76m-76 28h76" opacity=".5"/>
    <use href="#rib" fill="url(#edge)"/><use href="#rib" y="28" fill="url(#edge)"/>
    <path d="M12 399H229"/>
    <rect x="50" y="135" width="161" height="86" rx="4" fill="#292624"/>
    <path stroke="#fff" d="M53 217v-76q0-3 3-3h151" opacity=".72"/>
    <rect x="56" y="146" width="149" height="64" fill="#f5f3e9"/>
    <text x="130" y="188" text-anchor="middle" class="screen-size" font-family="monospace" font-size="26" fill="currentColor" stroke="none"/>
  </g>
</svg>`;

// Eight contacts, keyed leading edge and layered laminate of a microSD card.
export const card = `<svg class="card" viewBox="0 0 320 195" aria-hidden="true" fill="var(--paper)" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round">
  <defs>
    <path id="outline" d="M-62-58h124v110H46v21H28l-8 9h-82z"/>
    <pattern id="tracks" patternUnits="userSpaceOnUse" width="4" height="4"><path d="M0 0V4" opacity=".42"/></pattern>
    <path id="pin" d="M0 0h9v35H0z"/>
  </defs>
  <g transform="translate(159 104) matrix(.99 .44 -.84 .48 0 0)">
    <use href="#outline" fill="var(--panel)" stroke-dasharray="4 4" opacity=".7"/>
    <g class="lift">
      <g transform="translate(-19 -22)">
        <use href="#outline" fill="var(--shell)"/>
        <path d="M-62 82v-8l-8-2v-139l8 9zm90-9-8 9h-82l-8-9h82l8-9h18l8 9z" fill="url(#tracks)"/>
        <use href="#outline" x="-8" y="-9" fill="var(--paper)"/>
        <path d="M-70 59h79l9-10h20v15H20l-8 9h-82Z" fill="var(--shell)"/>
        <path d="M-66 56h67M-62-18H46m-108-4H46M-62 49v-53h42M41-6V40h-62" fill="none" opacity=".6"/>
        <g transform="translate(-60 -62)" fill="var(--shell)">
          <use href="#pin"/><use href="#pin" x="13"/><use href="#pin" x="26"/><use href="#pin" x="39"/><use href="#pin" x="52"/><use href="#pin" x="65"/><use href="#pin" x="78"/><use href="#pin" x="91"/>
        </g>
        <rect x="-35" y="1" width="45" height="32" rx="2" fill="url(#tracks)"/><circle cx="-29" cy="7" r="2"/>
        <path d="M16 0h13v16H16zm0 20h13v12H16zM-54 38h7l-3.5 7Z" fill="var(--wash)"/>
      </g>
    </g>
  </g>
</svg>`;
