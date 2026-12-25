/* Flamme Zogmate : un contour calculé, jamais étiré ni tourné.
   Module pur, sans dépendance ni navigateur : des nombres en entrée, des courbes de Bézier en sortie. Mêmes entrées, même contour.
   Repère : posée sur y = 368, centrée sur x = 199, corps d'environ 286 de large. viewBox conseillé : 20 0 360 380, débordement visible.

   contour(forme, t, niveau, etat)  -> attribut d d'un <path>
     forme  : adn(cle) ou adn(cle, 0..9)      t : secondes, 0 = pose fixe
     niveau : voix de 0 à 1                   etat : 'ok' | 'parle' | 'mic' | 'son' | 'afk'
   trace(forme, t, {niveau, pose, vie, penche, choc}) -> les mêmes courbes en nombres, avec les réglages fins */
const BASE=368,CX=199,RAD=Math.PI/180,TAU=Math.PI*2,lerp=(a,b,k)=>a+(b-a)*k,cl=(x,a=0,b=1)=>Math.max(a,Math.min(b,x));

/* Dix coiffures. m : mèches [x, y du bout, angle du bout, demi-ouverture, rayon du bout] ; v : creux entre deux mèches [x, y] ; g : largeur du corps */
export const COIFFURES=[
{n:'Mascotte',g:1,m:[[170,27,-35,30,11],[278,61,-10,28,13]],v:[[244,88]]},
{n:'Trident',g:1,m:[[112,66,-34,22,11],[212,2,12,20,12],[300,88,34,24,11]],v:[[148,112],[262,116]]},
{n:'Vague',g:1.02,m:[[112,98,-30,26,10],[262,26,62,24,12]],v:[[138,122]]},
{n:'Goutte',g:.95,m:[[186,-14,-22,17,11]],v:[]},
{n:'Couronne',g:1.03,m:[[84,108,-34,24,10],[150,24,-26,20,12],[236,62,-8,24,12],[312,102,26,24,10]],v:[[110,134],[204,110],[282,124]]},
{n:'Fourche',g:1,m:[[122,10,-36,21,12],[284,46,30,24,12]],v:[[214,122]]},
{n:'Balayée',g:1,m:[[104,42,-66,22,12],[218,58,-52,22,12],[300,98,-34,24,11]],v:[[190,96],[276,122]]},
{n:'Brasier',g:1.05,m:[[74,130,-42,24,9],[122,72,-30,22,11],[192,-4,-16,19,12],[266,48,8,22,12],[326,114,36,24,10]],v:[[98,146],[154,110],[238,98],[300,136]]},
{n:'Bougie',g:.88,m:[[212,-22,24,16,10],[270,96,28,26,10]],v:[[250,116]]},
{n:'Braise',g:1.08,m:[[140,60,-38,28,13],[244,84,20,30,12]],v:[[204,110]]}];

/* La clé d'une personne donne toujours la même flamme : une des neuf coiffures, retouchée, parfois retournée. La Mascotte (0) est réservée à la marque. */
export function adn(cle,coiffure){let h=2166136261;for(const c of cle)h=Math.imul(h^c.codePointAt(0),16777619)>>>0;const s=()=>{h=Math.imul(h^h>>>15,2246822519)>>>0;h=(h^h>>>13)>>>0;return h/4294967296};s();
 const C=COIFFURES[coiffure??1+Math.floor(s()*9)],j=coiffure===0?0:1,g=C.g*(1+(s()-.5)*.05*j),mir=j&&s()<.5?1:0,ph=s()*TAU;
 return{n:C.n,g,mir,ph,m:C.m.map(([x,y,a,o,r])=>[x+(s()-.5)*14*j,y+(s()-.5)*20*j,a+(s()-.5)*12*j,o,r]),v:C.v.map(([x,y])=>[x+(s()-.5)*6*j,y+(s()-.5)*10*j])}}

/* Une pose par état. grande : hauteur de la mèche la plus haute ; autres : celle des autres ; plie : les bouts retombent ; affaisse : le corps s'étale ; vif : ampleur du mouvement au repos.
   Pour passer d'un état à l'autre sans à-coup, on mélange deux poses avec melange(a, b, k). */
export const POSES={ok:{grande:1,autres:1,plie:0,affaisse:0,vif:1},mic:{grande:.5,autres:.26,plie:.1,affaisse:.04,vif:.45},son:{grande:.62,autres:.62,plie:1,affaisse:.03,vif:.3},afk:{grande:.42,autres:0,plie:.9,affaisse:.13,vif:.5}};
POSES.parle=POSES.ok;
export const melange=(a,b,k)=>{const o={};for(const n in b)o[n]=lerp(a[n]??b[n],b[n],k);return o};

export function trace(A,t=0,{niveau:l=0,pose:P=POSES.ok,vie=1,penche=0,choc=0}={}){
 const n=A.m.length,v=cl(vie),corps=1-(1-cl(v/.62))**2,en=cl(t),reveil=en*P.vif,L=[];
 /* onde qui monte de la base vers les pointes : lente au repos, rapide avec la voix */
 const onde=(y,q)=>reveil*(.62*Math.sin(t*2.3+y*.017+q+A.ph)+.38*Math.sin(t*3.7+y*.029+q*1.7))+en*l*1.25*Math.sin(t*9.4+y*.024+q*1.3+A.ph);
 const y0=lerp(352,232+P.affaisse*120,corps),toit=lerp(346,128+P.affaisse*330,corps),g=A.g*lerp(.42,1,corps)*(1+P.affaisse*.4);
 const G=[CX-143*g+onde(y0,0)*3,y0+4+onde(y0,2)*4],D=[CX+143*g+onde(y0,3)*3,y0-6+onde(y0,5)*4],haut=(y,h)=>toit-(128-y)*h*corps;
 /* sans mèche, le dessus du corps est un dôme : hauteur et pente à cet endroit */
 const dome=X=>{const e=cl((X-CX)/(143*g),-.96,.96);return[(1-Math.sqrt(1-e*e))*(y0-toit)*.9,Math.asin(e)*(y0-toit)/Math.max(60,143*g)/RAD*.8]};
 let top=0;for(let i=1;i<n;i++)if(A.m[i][1]<A.m[top][1])top=i;
 const k=A.m.map(([x,y,a,o,r],i)=>{const cote=(x-CX)/143,q=A.ph+i*2.4,T=1.05+.17*((i*5+3)%4),f=(t/T+i*.37+A.ph)%1,
   /* chaque mèche a son rythme : elle grimpe, lâche une flammèche, retombe */
   elan=f<.6?Math.sin(f/.6*Math.PI/2):Math.cos((f-.6)/.4*Math.PI/2),
   ampl=Math.min(1,100/Math.max(1,128-y)),souffle=reveil*(.09*Math.sin(t*1.9+q)+.06*Math.sin(t*3.1+q*2.1))+en*l*ampl*(.12+.62*elan*(.55+.45*Math.sin(t*4.3+q)**2)),
   pr=cl((v-.42-i*.06)/.42),h=Math.max(0,((i==top?P.grande:P.autres)+souffle*lerp(.5,1,P.vif)+choc*.4)*pr),H=Math.max(0,(128-y)*h),s=cl(h*1.55),b=onde(y,i*2.1);
   const X=CX+(x-CX)*g*lerp(.84,1,s)+b*(4+H*.105)*lerp(.4,1,s)+penche*H*.6+P.plie*s*cote*26+choc*cote*34,Z=dome(X);
   return{x:X,y:haut(y,h)+P.plie*s*Math.abs(cote)*14+Z[0]*(1-s),a:lerp(Z[1],a+onde(y-60,i*2.1)*(13+l*9)+penche*30+P.plie*(cote||.4)*70,s),o:lerp(86,o,s),r:r*lerp(.6,1,s),s,h,H,f,q}});
 const creux=A.v.map(([x,y],i)=>{const a=k[i],b=k[i+1],s=Math.min(a.s,b.s),X=CX+(x-CX)*g*lerp(.84,1,s)+onde(y,i*2.1+1)*(5+l*5)+penche*8;
   const Z=dome(X);return[cl(X,Math.min(a.x,b.x)+6,Math.max(a.x,b.x)-6),Z[0]*(1-s)+Math.max(haut(y,Math.min(1.05,(a.h+b.h)/2))+l*20*en+onde(y,i+4)*4,Math.max(a.y-dome(a.x)[0]*(1-a.s),b.y-dome(b.x)[0]*(1-b.s))+16*s),s,Z[1]*RAD]});
 const u=a=>[Math.sin(a*RAD),-Math.cos(a*RAD)],dir=(x,y)=>{const d=Math.hypot(x,y)||1;return[x/d,y/d]};
 /* un bord : une courbe, coupée en deux, dont le milieu suit l'onde. Le nombre de points ne change jamais */
 const T=[],bord=(P0,a,b,Q,q)=>{const d=Math.hypot(Q[0]-P0[0],Q[1]-P0[1]),p1=[P0[0]+a[0]*d*.45,P0[1]+a[1]*d*.45],p2=[Q[0]-b[0]*d*.42,Q[1]-b[1]*d*.42],w=(A,B)=>[(A[0]+B[0])/2,(A[1]+B[1])/2];
   const m1=w(P0,p1),m=w(p1,p2),m3=w(p2,Q),q1=w(m1,m),q2=w(m,m3),M=w(q1,q2),z=dir(q2[0]-q1[0],q2[1]-q1[1]),am=Math.min(8,d*.05)*onde(M[1],q),ro=onde(M[1]+50,q)*.09*cl(d/60),N=[-z[1]*am,z[0]*am],tn=(R,s)=>[M[0]+N[0]+(R[0]-M[0])-z[1]*s*ro*Math.hypot(R[0]-M[0],R[1]-M[1]),M[1]+N[1]+(R[1]-M[1])+z[0]*s*ro*Math.hypot(R[0]-M[0],R[1]-M[1])];
   T.push([m1,tn(q1,-1),[M[0]+N[0],M[1]+N[1]]],[tn(q2,1),m3,Q])};
 T.push([CX-3,BASE],[[CX-3-86*g,BASE],[G[0],lerp(BASE,G[1],.42)],G]);let O=G,ta=[0,-1];
 k.forEach((m,i)=>{const u1=u(m.a+m.o),u2=u(m.a-m.o),c=j=>Math.cos(j*RAD)*m.r,z=j=>Math.sin(j*RAD)*m.r,A1=[m.x-c(m.a+m.o),m.y+m.r-z(m.a+m.o)],A2=[m.x+c(m.a-m.o),m.y+m.r+z(m.a-m.o)],q=m.r*4/3*Math.tan((180-2*m.o)/4*RAD),N=creux[i];
   bord(O,ta,u1,A1,i*2.1);T.push([[A1[0]+u1[0]*q,A1[1]+u1[1]*q],[A2[0]+u2[0]*q,A2[1]+u2[1]*q],A2]);
   bord(A2,[-u2[0],-u2[1]],N?dir(lerp(Math.cos(N[3]),.28,N[2]),lerp(Math.sin(N[3]),.96,N[2])):[0,1],N?[N[0],N[1]]:D,i*2.1+.8);if(N){O=[N[0],N[1]];ta=dir(lerp(Math.cos(N[3]),.62,N[2]),lerp(Math.sin(N[3]),-.78,N[2]))}});
 T.push([[D[0],lerp(D[1],BASE,.6)],[CX-3+88*g,BASE],[CX-3,BASE]]);L.push(T);
 /* flammèches : le bout se détache, monte et s'éteint */
 const fort=cl((l-.42)*2.4)*en*v;if(fort>.02||v<1&&v>.55)k.forEach((m,i)=>{if((m.H<34&&v==1)||m.f<.5)return;const a=(m.f-.5)/.5,c=(A.m[i][0]-CX)/143,s=Math.sin(Math.min(1,a*4)*Math.PI/2)*(1-a)**.8*(15+Math.min(14,m.H*.1))*Math.max(fort,v<1?.7:0);if(s<1)return;
   const x=m.x+Math.sin(m.a*RAD)*10+Math.sin(a*6+m.q)*10*a+c*a*16+penche*40*a,y=m.y+8-a*92,w=onde(y,i)*s*.35;
   L.push([[x+w,y-s*2],[[x+s*.2+w*.6,y-s*1.05],[x+s*.95,y-s*.6],[x+s*.95,y+s*.1]],[[x+s*.95,y+s*.7],[x+s*.5,y+s],[x,y+s]],[[x-s*.5,y+s],[x-s*.95,y+s*.7],[x-s*.95,y+s*.1]],[[x-s*.95,y-s*.6],[x-s*.2+w*.6,y-s*1.05],[x+w,y-s*2]]])});
 if(A.mir)for(const T of L){T[0]=[398-T[0][0],T[0][1]];for(let i=1;i<T.length;i++)T[i]=T[i].map(([x,y])=>[398-x,y])}
 return L}
export const enSVG=L=>L.map(T=>`M${T[0].map(n=>n.toFixed(1)).join(' ')}`+T.slice(1).map(c=>'C'+c.flat().map(n=>n.toFixed(1)).join(' ')).join('')+'z').join('');
export const contour=(forme,t=0,niveau=0,etat='ok')=>enSVG(trace(forme,t,{niveau,pose:POSES[etat]||POSES.ok}));
