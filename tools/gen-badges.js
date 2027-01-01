#!/usr/bin/env node
/* Dessine les badges du profil, pour l'application et le client web.

    node tools/gen-badges.js            (demande playwright et son Chromium)

Une seule liste, lue par le registre (ses tests), l'application et la page :
`assets/badges.json`. Une seule image, `assets/badges.webp` : une case par badge,
COLONNES par ligne, en trois blocs qui se suivent : débloqués, verrouillés sur fond
sombre, verrouillés sur fond clair.

Repère : un carré de 100, centré en zéro. Le dessin tient dans un disque de rayon 32.
c.A est crème, c.B la couleur claire de la famille, c.C le fond du disque.

Ne jamais changer le numéro d'un badge : il est dans les preuves signées par le
registre, et dans ce que chacun a choisi de montrer. Un nouveau badge prend le numéro
suivant, même au milieu d'une famille. Ce qui le donne est dans `medals.rs`. */
'use strict';
const fs = require('fs'), path = require('path');
const ASSETS = path.join(__dirname, '../assets/');
const CASE = 72, COLONNES = 18;

// Ancienneté : nom, mois d'attente (zéro : une semaine), clair, sombre, carrés du bord.
const AGES = [
  ["Étincelle", 0, '#d9a273', '#8a5a35', 2],
  ["Bougie", 1, '#ffd27a', '#c98a1e', 2],
  ["Torche", 3, '#ffab5c', '#d9621a', 2],
  ["Lanterne", 6, '#ff8163', '#c23a22', 2],
  ["Feu de camp", 12, '#ff6f91', '#b8204c', 3],
  ["Brasier", 24, '#e07bea', '#8d25a8', 3],
  ["Fournaise", 36, '#a78bff', '#5530c4', 3],
  ["Volcan", 60, '#6fa8ff', '#1c55c0', 4],
  ["Comète", 120, '#62dff0', '#0c7f96', 4],
  ["Étoile", 180, '#6be8b0', '#148458', 4],
  ["Soleil", 240, '#ffe45c', '#d99a00', 4],
];

const FP='M196 368C110 368 56 312 56 236C56 156 112 124 142 84C156 65 160 48 158 32C157 20 168 14 179 19C214 35 236 60 244 88C254 82 262 72 266 60C270 50 282 49 289 58C322 100 342 160 342 226C342 312 284 368 196 368z';
const n=v=>+v.toFixed(2);
// flamme de la mascotte : pied en (x,y), hauteur h
const fl=(x,y,h,c,flip)=>{const s=h/354;return `<path transform="translate(${n(x)} ${n(y)}) scale(${n((flip?-1:1)*s*1e3)/1e3} ${n(s*1e3)/1e3}) translate(-199 -368)" fill="${c}" d="${FP}"/>`};
const fire=(x,y,h,c,f)=>fl(x,y,h,c.B,f)+fl(x,y-h*.05,h*.52,c.A,f);
const spark=(x,y,r,k,c)=>{const q=r*k;return `<path fill="${c}" d="M${x} ${y-r}Q${x+q} ${y-q} ${x+r} ${y}Q${x+q} ${y+q} ${x} ${y+r}Q${x-q} ${y+q} ${x-r} ${y}Q${x-q} ${y-q} ${x} ${y-r}z"/>`};
const star=(x,y,r,i,c,w=0)=>{let p=[];for(let a=0;a<10;a++){const t=-Math.PI/2+a*Math.PI/5,q=a%2?i:r;p.push(n(x+q*Math.cos(t))+' '+n(y+q*Math.sin(t)))}return `<path d="M${p.join('L')}z" fill="${c}" stroke="${c}" stroke-width="${w}" stroke-linejoin="round"/>`};
const rr=(x,y,w,h,r,c,t='')=>`<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${c}" ${t}/>`;
const D={
'Étincelle':c=>spark(-3,3,25,.13,c.B)+spark(-3,3,15,.2,c.A)+spark(17,-15,9,.16,c.A)+spark(15,20,6,.16,c.B),
'Bougie':c=>fire(0,-3,25,c)+rr(-1.2,-5,2.4,7,1,c.C)+rr(-9,1,18,24,3,c.A)+`<path fill="${c.B}" d="M-9 4a3 3 0 0 1 3-3h12a3 3 0 0 1 3 3v9a2.3 2.3 0 0 1-4.6 0v-3a2 2 0 0 0-4 0v7a2.3 2.3 0 0 1-4.6 0v-8a2.4 2.4 0 0 0-4.8 0z"/>`+rr(-17,23,34,5,2.5,c.B),
'Torche':c=>`<g transform="rotate(20) translate(1 1)">`+`<path fill="${c.A}" d="M-5 4H5L2.6 28a2.6 2.6 0 0 1-5.2 0z"/>`+rr(-9,0,18,7,2.5,c.B)+rr(-9,2.6,18,1.8,0,c.C)+`</g>`+fire(3,1,30,c),
'Lanterne':c=>`<path d="M-9 -17a9 9.5 0 0 1 18 0" fill="none" stroke="${c.A}" stroke-width="3"/>`+`<path fill="${c.A}" d="M-7 -20H7L15 -11H-15z"/>`+rr(-13,-11,26,30,2,c.B)+rr(-9.5,-8,19,24,2,c.C)+fl(0,14.5,19,c.B)+fl(0,13.5,10.5,c.A)+rr(-16,18,32,6.5,2.5,c.A),
'Feu de camp':c=>fire(0,17,40,c)+rr(-23,14,46,7.5,3.7,c.A,'transform="rotate(17 0 18)"')+rr(-23,14,46,7.5,3.7,c.A,'transform="rotate(-17 0 18)"')+`<circle cx="-20.5" cy="24.2" r="1.9" fill="${c.C}"/><circle cx="20.5" cy="24.2" r="1.9" fill="${c.C}"/>`,
'Brasier':c=>fl(-13,8,25,c.B,1)+fl(13,8,25,c.B)+fl(0,8,37,c.B)+fl(0,8,21,c.A)+`<path d="M-11 15L-16 28M11 15L16 28" stroke="${c.A}" stroke-width="4" stroke-linecap="round"/>`+`<path fill="${c.A}" d="M-21 7H21C20 17 12 21 0 21S-20 17-21 7z"/>`+rr(-24,3.5,48,5.5,2.7,c.A)+[-10,0,10].map(x=>`<circle cx="${x}" cy="13.5" r="2" fill="${c.C}"/>`).join(''),
'Fournaise':c=>rr(6,-29,10,14,1.5,c.B)+rr(4,-31,14,5,1.5,c.A)+`<path fill="${c.A}" d="M-23 24V-3C-23 -13 -14 -19 0 -19S23 -13 23 -3V24z"/>`+`<path stroke="${c.C}" stroke-width="1.7" opacity=".55" fill="none" d="M-23 -3H-13M-23 8H-14M-23 17H-14M23 -3H13M23 8H14M23 17H14M0 -19V-13M-12 -16L-9 -10M12 -16L9 -10"/>`+`<path fill="${c.C}" d="M-14 24V3C-14 -6 -8 -11 0 -11S14 -6 14 3V24z"/>`+fl(0,23,28,c.B)+fl(0,22,15,c.A)+rr(-26,22,52,5.5,2.5,c.B),
'Volcan':c=>`<path fill="${c.A}" d="M-26 23C-17 19 -13 6 -9 -5H9C13 6 17 19 26 23z"/>`+`<path fill="${c.B}" d="M-9.3 -5H9.3L12 3C11 7 8.500 7 8 3C7 0 4 1 4 5V13C4 17-1 17-1 13V6C-1 2-4 2-4.500 6C-5 10-10 10-11.500 3z"/>`+fl(0,-3,24,c.B)+fl(0,-4,12,c.A)+`<circle cx="-15" cy="-13" r="3" fill="${c.B}"/><circle cx="16" cy="-14" r="2.600" fill="${c.B}"/><circle cx="-11" cy="-23" r="2" fill="${c.A}"/><circle cx="13" cy="-23" r="1.800" fill="${c.A}"/>`,
'Comète':c=>`<g transform="rotate(-45)"><path fill="${c.B}" d="M-13 -12C2 -13 14 -9 34 -8C24 -5 21 -4 17 -3C25 -2 33 0 38 1C26 3 20 4 15 5C22 7 26 8 30 10C14 11 2 13 -13 12z"/><path fill="${c.C}" opacity=".35" d="M-10 -7C4 -7 10 -3 22 0C10 3 4 7 -10 7z"/><circle cx="-13" cy="0" r="12" fill="${c.A}"/><circle cx="-16.500" cy="-3" r="2.800" fill="${c.B}"/><circle cx="-11" cy="5" r="2" fill="${c.B}"/></g>`+spark(-17,-15,6,.16,c.A)+spark(18,17,5,.16,c.A),
'Étoile':c=>star(0,2,25,12.5,c.B,5)+star(0,2,16,8,c.A,3)+spark(-22,-17,5.5,.16,c.A)+spark(22,-17,5.5,.16,c.A)+`<circle cx="0" cy="29.500" r="1.800" fill="${c.A}"/>`,
'Soleil':c=>Array.from({length:12},(_,i)=>`<path transform="rotate(${i*30})" fill="${i%2?c.B:c.A}" d="M-4.500 -18L0 ${i%2?-26:-31}L4.500 -18z"/>`).join('')+`<circle r="18.500" fill="${c.C}"/><circle r="16.500" fill="${c.A}"/>`+`<g transform="translate(-26.300 -26.500) scale(.132)"><path d="M92 229L184 239C184 307.6 92 307.6 92 229z" fill="${c.C}"/><path d="M124.2 230.5L170.2 235.5C170.2 282 124.2 282 124.2 230.5z" fill="${c.A}"/><path d="M216 239L308 229C308 307.6 216 307.6 216 239z" fill="${c.C}"/><path d="M248.2 233.5L294.2 228.5C294.2 282 248.2 282 248.2 233.5z" fill="${c.A}"/></g>`};

// Les autres familles : nom, condition, dessin.
const familles=()=>{
const p=(d,f,x='')=>`<path d="${d}" fill="${f}" ${x}/>`;
const s=(d,k,w=3.5,x='')=>`<path d="${d}" fill="none" stroke="${k}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round" ${x}/>`;
const o=(x,y,r,f)=>`<circle cx="${x}" cy="${y}" r="${r}" fill="${f}"/>`;
const g=(t,b)=>`<g transform="${t}">${b}</g>`;
const eyes=(x,y,k,c,d)=>g(`translate(${x} ${y}) scale(${k})`,p('M-9 -3.4L-1 -2.4C-1 4 -9 4 -9 -3.4zM1 -2.4L9 -3.4C9 4 1 4 1 -2.4z',c));
const poly=(m,r,rot=0,w=8)=>c=>{let a=[];for(let i=0;i<m;i++){const t=rot+i*2*Math.PI/m;a.push(n(r*Math.cos(t))+' '+n(r*Math.sin(t)))}return `<path d="M${a.join('L')}z" fill="${c}" stroke="${c}" stroke-width="${w}" stroke-linejoin="round"/>`};
const ring=(m,R,r,k)=>Array.from({length:m},(_,i)=>{const t=(i+.5)*2*Math.PI/m;return o(n(R*Math.cos(t)),n(R*Math.sin(t)),r,k)}).join('');
const teeth=(m,w,h,y,k,r=2)=>Array.from({length:m},(_,i)=>rr(-w/2,y,w,h,r,k,`transform="rotate(${i*360/m})"`)).join('');
const bulle=(x,y,w,h,f,flip)=>rr(x,y,w,h,7,f)+p(flip?`M${x+w-14} ${y+h-2}L${x+w-6} ${y+h+7}L${x+w-5} ${y+h-6}z`:`M${x+14} ${y+h-2}L${x+6} ${y+h+7}L${x+5} ${y+h-6}z`,f);
const micro=(c,x=0,y=0)=>g(`translate(${x} ${y})`,rr(-7,-23,14,27,7,c.A)+s('M-13 -5V-2A13 13 0 0 0 13 -2V-5',c.B)+s('M0 11V20M-9 21H9',c.B)+s('M-3 -14H3M-3 -8H3',c.C,1.8));
const coupe=(c)=>s('M-14 -16H-22C-22 -5 -17 -1 -11 0M14 -16H22C22 -5 17 -1 11 0',c.B,3.6)+p('M-15 -21H15C15 -4 11 6 0 6S-15 -4 -15 -21z',c.A)+rr(-2.5,5,5,11,1,c.A)+rr(-12,15,24,7,2.5,c.B);
return [
{id:'arrivee',nom:'Arrivée',clair:'#6fe3d2',sombre:'#14806f',
 bord:k=>ring(12,40,9,k)+o(0,0,42,k),b:[
 ["Bienvenue","Rejoindre un premier serveur",c=>p('M-16 25V-13C-16 -21 -9 -25 0 -25S16 -21 16 -13V25z',c.B)+p('M-11 25V-12C-11 -17 -7 -20 0 -20S11 -17 11 -12V25z',c.C)+p('M-11 25V-12C-11 -17 -8 -19.500 -3 -20L5 -14V26z',c.A)+o(1,6,1.9,c.C)+rr(-22,24,44,4.5,2.2,c.B)],
 ["À ton image","Personnaliser sa flamme",c=>fl(0,26,46,c.B)+rr(-17,2,15,11,4.5,c.A)+rr(1,2,15,11,4.5,c.A)+s('M-3 6H2',c.A,3)+rr(-14,5,9,5,2.2,c.C)+rr(4,5,9,5,2.2,c.C)+s('M-5 18Q0 21 5 18',c.C,2.4)],
 ["Premier ami","Ajouter un ami",c=>fl(-11,21,34,c.B)+fl(12,21,40,c.A,1)+eyes(-11,12,.95,c.C)+eyes(12,10,1.05,c.C)],
 ["Allô","Passer un premier appel direct",c=>g('rotate(-8)',p('M-20 -17C-16 -23 -11 -22 -9 -17L-6 -9C-5 -6 -7 -4 -10 -2C-7 5 -2 10 5 13C7 10 9 8 12 9L20 12C25 14 26 19 20 23C4 32 -30 2 -20 -17z',c.A))+s('M5 -9A9 9 0 0 1 11 -2M7 -19A19 19 0 0 1 21 -4',c.B,3.8)],
 ["Compte à l'abri","Sauvegarder son compte",c=>p('M0 -27C7 -21 15 -19 23 -19C24 4 17 20 0 28C-17 20 -24 4 -23 -19C-15 -19 -7 -21 0 -27z',c.B)+p('M0 -20C5 -16 11 -14 17 -14C17 3 12 14 0 21C-12 14 -17 3 -17 -14C-11 -14 -5 -16 0 -20z',c.C)+o(0,-4,6,c.A)+p('M-2.600 -1H2.600L4.500 12H-4.500z',c.A)],
 ["Chez toi","Réunir trois personnes sur son serveur",c=>rr(10,-23,7,14,1.5,c.B)+p('M-17 -2H17V24H-17z',c.A)+s('M-24 0L0 -21L24 0',c.B,6)+rr(-8,4,16,20,3,c.C)+fl(0,22,15,c.B)],
 ["Bien installé","Avoir les six badges Arrivée",c=>rr(-17,-20,34,32,9,c.B)+rr(-25,-3,12,24,5.5,c.A)+rr(13,-3,12,24,5.5,c.A)+rr(-14,6,28,13,3,c.A)+fl(0,8,23,c.A)+eyes(0,2.5,.75,c.C)+s('M-17 23V26M17 23V26',c.B,4)]]},
{id:'vocal',nom:'Vocal',clair:'#7fb4ff',sombre:'#2459bd',
 bord:k=>o(0,-2,45,k)+p('M-38 14L-41 47L-8 40z',k,`stroke="${k}" stroke-width="5" stroke-linejoin="round"`),b:[
 ["Murmure","10 jours de vocal",c=>micro(c)],
 ["Causerie","30 jours de vocal",c=>bulle(-25,-20,33,23,c.B)+bulle(-7,-3,32,21,c.A,1)+[1,9,17].map(x=>o(x,7.5,2.2,c.C)).join('')],
 ["Grande voix","100 jours de vocal",c=>g('rotate(-14)',p('M-20 -7H-8L14 -20V20L-8 7H-20C-24 7 -24 -7 -20 -7z',c.A)+rr(12,-22,6,44,3,c.B)+p('M-16 8H-7L-4 22H-12z',c.B)+s('M23 -8Q27 0 23 8',c.B,3.5))],
 ["Toute l'année","365 jours de vocal",c=>rr(-23,-19,46,43,6,c.A)+p('M-23 -7V-13A6 6 0 0 1 -17 -19H17A6 6 0 0 1 23 -13V-7z',c.B)+s('M-12 -24V-15M12 -24V-15',c.A,4)+fire(0,21,25,{A:c.A,B:c.C})],
 ["Grande tablée","Un vocal à cinq ou plus",c=>[[-20,4,18],[20,4,18],[-11,-5,20],[11,-5,20],[0,-8,23]].map(([x,y,h],i)=>fl(x,y,h,i<4&&i>1?c.A:c.B,i%2)).join('')+rr(-30,3,60,7,3.5,c.A)+rr(-21,9,5.500,16,2,c.B)+rr(15.500,9,5.500,16,2,c.B)]]},
{id:'quetes',nom:'Quêtes',clair:'#c79bff',sombre:'#6a35c9',
 bord:poly(6,45,Math.PI/6),b:[
 ["Apprenti","10 défis du jour",c=>rr(-16,-21,32,42,2,c.A)+rr(-21,-25,42,8,4,c.B)+rr(-21,17,42,8,4,c.B)+s('M-9 -8L-6.500 -5L-2 -11M-9 5L-6.500 8L-2 2',c.C,2.8)+s('M4 -8H10M4 5H10',c.C,2.8)],
 ["Aventurier","50 défis du jour",c=>o(0,0,27,c.B)+o(0,0,21.5,c.C)+teeth(4,2.6,5,-20,c.B,1)+g('rotate(38)',p('M0 -18L6 0H-6z',c.A)+p('M0 18L6 0H-6z',c.B))+o(0,0,2.4,c.C)],
 ["Héros","200 défis du jour",c=>[45,-45].map((a,i)=>g(`rotate(${a})`,p('M-3.600 -24L0 -31L3.600 -24V10H-3.600z',i?c.A:c.B)+rr(-10,9,20,4.6,2.3,i?c.B:c.A)+rr(-2.3,12,4.6,12,2,i?c.A:c.B)+o(0,25,3.4,i?c.B:c.A))).join('')],
 ["Légende","500 défis du jour",c=>p('M-24 15L-28 -12L-13 -1L0 -21L13 -1L28 -12L24 15z',c.A,`stroke="${c.A}" stroke-width="3" stroke-linejoin="round"`)+rr(-25,17,50,7,3,c.B)+o(-28,-14,3.6,c.B)+o(28,-14,3.6,c.B)+o(0,-24,4,c.B)+fl(0,13,17,c.B)],
 ["Semaine parfaite","Les quatre défis d'une même semaine",c=>[[-13,-13],[13,-13],[-13,13],[13,13]].map(([x,y],i)=>rr(x-11,y-11,22,22,5.5,i%3?c.B:c.A)+s(`M${x-5} ${y}L${x-1.5} ${y+4}L${x+5.5} ${y-4.5}`,c.C,3.4)).join('')],
 ["Fin de saison","Le dernier palier d'une saison",c=>p('M-25 22L-7 -12L2 1L10 -9L26 22z',c.B,`stroke="${c.B}" stroke-width="2" stroke-linejoin="round"`)+p('M-7 -13L-15.500 0.500L-10 -2L-6 3L-1 -1.500L1 0z',c.A)+s('M-7 -12V-30',c.A,2.8)+p('M-6 -30L11 -24.500L-6 -18.500z',c.A)]]},
{id:'joueur',nom:'Joueur',clair:'#ff8fa6',sombre:'#c22f52',
 bord:(k,c)=>o(0,0,48,k)+Array.from({length:8},(_,i)=>`<path d="M-7 -48.500A49 49 0 0 1 7 -48.500L5.600 -39H-5.600z" fill="${c.R}" transform="rotate(${i*45})"/>`).join(''),b:[
 ["Première partie","Jouer à un jeu",c=>g('rotate(-12)',rr(-19,-19,38,38,8,c.A)+[[-9,-9],[9,-9],[0,0],[-9,9],[9,9]].map(([x,y])=>o(x,y,3.7,c.C)).join(''))],
 ["Première victoire","Gagner une partie",c=>coupe(c)+star(0,-9,7,3.2,c.B)],
 ["Pilier de comptoir","Jouer 25 jours différents",c=>p('M-15 -13H15C25 -13 29 4 28 13C27 20 19 20 15 13L11 7H-11L-15 13C-19 20 -27 20 -28 13C-29 4 -25 -13 -15 -13z',c.A)+s('M-14 -7V3M-19 -2H-9',c.C,3.4)+o(12,2,2.6,c.B)+o(18,-4,2.6,c.B)+s('M0 -13C0 -20 7 -18 7 -26',c.B,3)],
 ["Gribouilleur","Gagner 10 parties de Gribouille",c=>s('M-24 20C-16 10 -12 27 -4 20S8 14 12 23',c.B,4)+g('translate(4 -4) rotate(40)',rr(-6,-26,12,8,3,c.B)+rr(-6,-17,12,25,0,c.A)+p('M-6 8H6L0 20z',c.B)+p('M-2.200 15.500H2.200L0 20z',c.A))],
 ["As du bluff","Gagner 10 parties de poker",c=>g('rotate(-14 0 20)',rr(-19,-22,27,39,4,c.B))+g('rotate(10 0 20)',rr(-10,-22,29,42,4,c.A)+p('M4.500 -13C8 -7 15 -4 15 2.500C15 8 8.500 9 6 5.500L8 12H1L3 5.500C.500 9 -6 8 -6 2.500C-6 -4 1 -7 4.500 -13z',c.C))],
 ["Fin limier","Gagner 10 parties de Qui a soufflé ?",c=>s('M11 11L23 23',c.B,8)+o(-4,-4,21,c.A)+o(-4,-4,16,c.C)+fl(-4,8,24,c.B)+eyes(-4,1.5,.8,c.C)],
 ["Chef de meute","Gagner 10 parties de Loup-garou",c=>p('M-23 -27L-8 -15H8L23 -27C26 -12 25 -2 20 6L7 24H-7L-20 6C-25 -2 -26 -12 -23 -27z',c.A)+p('M-19 -19L-11 -13L-18 -6zM19 -19L11 -13L18 -6z',c.C)+p('M-21 4L-9 6L-4 20L-6.500 24H-7zM21 4L9 6L4 20L6.500 24H7z',c.B)+p('M-14 -4L-4 1C-6 5 -13 4 -14 -4zM14 -4L4 1C6 5 13 4 14 -4z',c.C)+p('M-4.500 16H4.500L0 22z',c.C)],
 ["Touche-à-tout","Gagner aux quatre jeux",c=>rr(-24,-24,23,23,5,c.A)+rr(1,-24,23,23,5,c.B)+rr(-24,1,23,23,5,c.B)+rr(1,1,23,23,5,c.A)+g('translate(-12.500 -12.500) rotate(40)',rr(-2.6,-9,5.2,12,1,c.C)+p('M-2.600 4H2.600L0 9.500z',c.C))+p('M12.500 -21C14.500 -17 20 -15 20 -11C20 -7.500 16 -7 14.200 -9L15.500 -4.500H9.500L10.800 -9C9 -7 5 -7.500 5 -11C5 -15 10.500 -17 12.500 -21z',c.C)+fl(-12.5,20.5,16,c.C)+p('M5 5L10 8.500H15L20 5C21 11 20 14 14.500 20H10.500C5 14 4 11 5 5z',c.C)]]},
{id:'contributeur',nom:'Contributeur',clair:'#a8e07a',sombre:'#4c8a22',
 bord:k=>teeth(12,14,16,-50,k,3)+o(0,0,43,k),b:[
 ["Bonne idée","Une idée retenue",c=>p('M0 -25C-11 -25 -18 -17 -18 -8C-18 1 -11 4 -9 12H9C11 4 18 1 18 -8C18 -17 11 -25 0 -25z',c.A)+rr(-8.5,14,17,4.5,2.2,c.B)+rr(-6,20,12,4.5,2.2,c.B)+fl(0,8,21,c.B)],
 ["Chasseur de bugs","Un problème signalé et retenu",c=>s('M-13 -5L-23 -11M-14 5H-25M-13 13L-22 20M13 -5L23 -11M14 5H25M13 13L22 20',c.B,3.4)+s('M-5 -17L-10 -25M5 -17L10 -25',c.B,3)+p('M-10 -10C-10 -21 10 -21 10 -10z',c.B)+p('M-14 -8H14C17 10 10 24 0 24S-17 10 -14 -8z',c.A)+s('M0 -7V23',c.C,2.4)+o(-7,2,2.6,c.C)+o(7,2,2.6,c.C)+o(-5.500,12,2.2,c.C)+o(5.500,12,2.2,c.C)],
 ["Coup de main","5 feedbacks retenus",c=>g('rotate(45)',p('M-4.500 -8V22A4.500 4.500 0 0 0 4.500 22V-8C11 -11 13 -18 10 -25L4 -18H-4L-10 -25C-13 -18 -11 -11 -4.500 -8z',c.A)+o(0,21,1.9,c.C))+g('rotate(-45)',rr(-5,-26,10,20,4,c.B)+rr(-1.8,-7,3.6,24,0,c.B)+p('M-3.500 16H3.500L2.500 27H-2.500z',c.B))],
 ["Bâtisseur","10 feedbacks réalisés dans l'app",c=>g('rotate(35)',rr(-3.4,-12,6.8,40,3,c.B)+p('M-18 -25H9C16 -25 20 -20 21 -13C16 -16 13 -14 11 -11H-18C-20 -11 -20 -25 -18 -25z',c.A))+rr(1,18,17,7.5,2,c.B)+rr(9,8.5,17,7.5,2,c.A)],
 ["Pilier","25 feedbacks réalisés dans l'app",c=>rr(-23,-24,46,7,2.5,c.A)+rr(-18,-15,36,4.500,2,c.B)+rr(-14,-9,28,27,0,c.A)+s('M-7 -6V15M0 -6V15M7 -6V15',c.C,2.6)+rr(-18,17,36,4.500,2,c.B)+rr(-23,22.500,46,6,2.5,c.A)]]},
{id:'scene',nom:'Partage et clips',clair:'#ffbf6b',sombre:'#c4681a',
 bord:k=>rr(-46,-46,92,92,20,k),b:[
 ["En direct","Montrer son écran à quelqu'un",c=>rr(-26,-20,52,35,5,c.A)+rr(-21.500,-15.500,43,26,2,c.C)+p('M-6 -11L9 -2.500L-6 6z',c.B)+rr(-3.5,15,7,6,0,c.B)+rr(-13,20,26,5,2.5,c.B)],
 ["Clap !","Un premier clip",c=>rr(-24,-7,48,31,4,c.A)+rr(-24,-7,48,8,1,c.B)+g('rotate(-14 -23 -9)',rr(-24,-18,48,9,2,c.B)+p('M-16 -18H-8L-13 -9H-21zM-1 -18H7L2 -9H-6zM14 -18H22L17 -9H9z',c.A))+p('M-5 6L8 13L-5 20z',c.C)],
 ["Tête d'affiche","25 jours avec un partage regardé",c=>p('M-7 -18L-24 24H24L7 -18z',c.B,'opacity=".45"')+rr(-11,-29,22,12,4,c.A)+`<ellipse cx="0" cy="24" rx="24" ry="4.500" fill="${c.B}"/>`+fl(0,24,31,c.A)+eyes(0,15.5,1,c.C)]]},
{id:'bande',nom:'Bande',clair:'#ff9ed8',sombre:'#b23a86',
 bord:k=>ring(6,28,21,k)+o(0,0,41,k),b:[
 ["Main tendue","Un ami parrainé",c=>rr(-25,-12,50,35,4,c.A)+s('M-23 -9L0 9L23 -9',c.C,3)+fl(0,3,29,c.B)],
 ["Rassembleur","5 amis parrainés",c=>Array.from({length:5},(_,i)=>{const t=-Math.PI/2+i*2*Math.PI/5;return fl(n(21*Math.cos(t)),n(21*Math.sin(t)+8),17,i%2?c.B:c.A)}).join('')+fire(0,11,20,c)],
 ["Grande famille","15 amis parrainés",c=>rr(-3.5,2,7,24,2,c.B)+s('M0 14L-11 5M0 10L11 3',c.B,4)+[[-14,-2,11],[14,-3,11],[0,-13,13],[0,0,11]].map(([x,y,r])=>o(x,y,r,c.A)).join('')+[[-14,4],[14,3],[0,-7]].map(([x,y])=>fl(x,y,14,c.B)).join('')+rr(-14,24,28,4.500,2.200,c.B)],
 ["Bonne surprise","Offrir un objet à quelqu'un",c=>s('M0 -11C-6 -24 -18 -22 -14 -14C-12 -10 -5 -11 0 -11C5 -11 12 -10 14 -14C18 -22 6 -24 0 -11z',c.B,4)+rr(-24,-11,48,11,3,c.A)+rr(-20,2,40,23,3,c.A)+rr(-4,-11,8,36,0,c.B)],
 ["Cœur sur la main","Offrir 10 objets",c=>p('M0 9C-13 0 -19 -7 -19 -15C-19 -26 -5 -29 0 -18C5 -29 19 -26 19 -15C19 -7 13 0 0 9z',c.B)+p('M-26 11H-17C-10 11 -8 14 -2 14H6C11 14 11 20 6 20H-1H8L20 13C25 11 28 15 24 19L12 27H-12L-17 25H-26z',c.A)]]},
{id:'garde-robe',nom:'Garde-robe',clair:'#ffe27a',sombre:'#a8820f',
 bord:poly(8,44,Math.PI/8,8),b:[
 ["Coquet","Posséder 10 objets",c=>s('M0 -10V-14C6 -15 7 -25 0 -25C-4 -25 -6 -22 -6 -19',c.B,3.6)+`<path d="M0 -10L25 11C27 14 25 17 22 17H-22C-25 17 -27 14 -25 11z" fill="none" stroke="${c.A}" stroke-width="5" stroke-linejoin="round"/>`],
 ["Collectionneur","Posséder 50 objets",c=>p('M-24 -3V-8C-24 -17 -18 -21 -11 -21H11C18 -21 24 -17 24 -8V-3z',c.B)+rr(-24,0,48,23,3,c.A)+rr(-17,-21,5,44,0,c.C,'opacity=".35"')+rr(12,-21,5,44,0,c.C,'opacity=".35"')+rr(-6,-6,12,14,3,c.C)+o(0,0,2.6,c.B)+rr(-1.2,0,2.4,5,1,c.B)],
 ["Pièce unique","Posséder un objet mythique",c=>p('M-15 -19H15L27 -5L0 25L-27 -5z',c.B,`stroke="${c.B}" stroke-width="2" stroke-linejoin="round"`)+p('M-8 -5L0 -19L8 -5L0 25z',c.A)+s('M-27 -5H27M-15 -19L-8 -5M15 -19L8 -5',c.C,1.7)+spark(21,-22,7,.16,c.A)]]}
]};


const mix=(a,b,t)=>'#'+[1,3,5].map(i=>Math.round(parseInt(a.slice(i,i+2),16)*(1-t)+parseInt(b.slice(i,i+2),16)*t).toString(16).padStart(2,'0')).join('');
const SOMBRE={E:'#3b3c43',R:'#5a5c65',F:'#26272c',A:'#a9abb5',B:'#74767f',C:'#26272c'};
const CLAIR={E:'#d0d2d9',R:'#b6b8c2',F:'#f1f1f4',A:'#868893',B:'#afb1bb',C:'#f1f1f4'};
const h=50*Math.SQRT1_2;
const attente=m=>'Membre depuis '+(!m?'une semaine':m<12?m+' mois':m===12?'1 an':m/12+' ans');
const ALPHA={nom:'Flamme Alpha',but:"Compte créé avant l'arrivée de ce badge",clair:'#ffd27a',sombre:'#ff502b',bord:k=>[0,30,60].map(a=>rr(n(-h),n(-h),n(2*h),n(2*h),2,k,`transform="rotate(${a})"`)).join(''),d:c=>{const o=c.A==='#fff8ec'?'#ff502b':c.A;return fl(0,27,55,o)+`<g transform="translate(-30.900 -30.170) scale(.1554)"><path d="M92 229L184 239C184 307.6 92 307.6 92 229z" fill="${c.C}"/><path d="M124.2 230.5L170.2 235.5C170.2 282 124.2 282 124.2 230.5z" fill="${o}"/><path d="M216 239L308 229C308 307.6 216 307.6 216 239z" fill="${c.C}"/><path d="M248.2 233.5L294.2 228.5C294.2 282 248.2 282 248.2 233.5z" fill="${o}"/></g>`+spark(-21,-13,7,.16,c.R)+spark(22,-15,5,.16,c.R)}};
// Un numéro par badge, dans l'ordre où ils ont été créés.
let numero=0;
const FAMILLES=[
  {id:'anciennete',nom:'Ancienneté',b:AGES.map(([nom,mois,clair,sombre,carres])=>({nom,mois,but:attente(mois),clair,sombre,d:D[nom],bord:k=>Array.from({length:carres},(_,i)=>rr(n(-h),n(-h),n(2*h),n(2*h),2,k,`transform="rotate(${90*i/carres})"`)).join('')}))},
  ...familles().map(f=>({id:f.id,nom:f.nom,b:f.b.map(([nom,but,d])=>({nom,but,d,clair:f.clair,sombre:f.sombre,bord:f.bord}))})),
  {id:'special',nom:'Spécial',b:[ALPHA]},
].map(f=>({...f,b:f.b.map(b=>({n:++numero,...b}))}));

function svg(b,gris){
  const F=mix(b.sombre,'#120d14',.62),c=gris||{E:b.sombre,R:b.clair,F,A:'#fff8ec',B:b.clair,C:F};
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="-52 -52 104 104">${b.bord(c.E,c)}<circle r="38" fill="${c.R}"/><circle r="35.5" fill="${c.F}"/>${b.d(c)}</svg>`;
}

(async()=>{
  const liste=FAMILLES.map(f=>({id:f.id,nom:f.nom,badges:f.b.map(({n,nom,but,mois})=>({n,nom,but,mois}))}));
  const ligne=f=>`  { "id": ${JSON.stringify(f.id)}, "nom": ${JSON.stringify(f.nom)}, "badges": [\n${f.badges.map(b=>'    '+JSON.stringify(b)).join(',\n')}\n  ] }`;
  fs.writeFileSync(ASSETS+'badges.json',`[\n${liste.map(ligne).join(',\n')}\n]\n`);
  const tous=FAMILLES.flatMap(f=>f.b),images=[null,SOMBRE,CLAIR].flatMap(g=>{
    const bloc=tous.map(b=>svg(b,g));
    while(bloc.length%COLONNES)bloc.push('');
    return bloc;
  });
  const {chromium}=require('playwright'),nav=await chromium.launch(),page=await nav.newPage();
  const webp=await page.evaluate(async({images,CASE,COLONNES})=>{
    const c=document.createElement('canvas');c.width=CASE*COLONNES;c.height=CASE*Math.ceil(images.length/COLONNES);
    const x=c.getContext('2d');
    for(const [i,s] of images.entries()){
      if(!s)continue;
      const im=new Image(CASE,CASE);im.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(s.replace('<svg ',`<svg width="${CASE}" height="${CASE}" `));
      await im.decode();x.drawImage(im,i%COLONNES*CASE,Math.floor(i/COLONNES)*CASE,CASE,CASE);
    }
    return c.toDataURL('image/webp',.92).split(',')[1];
  },{images,CASE,COLONNES});
  await nav.close();
  fs.writeFileSync(ASSETS+'badges.webp',Buffer.from(webp,'base64'));
  console.log(`${tous.length} badges`);
})();
