export const SITE = {
  name: 'Morelli Building & Real Estate',
  shortName: 'Morelli Building',
  founder: 'Dott. Salvatore Morelli',
  foundedYear: 1992,
  tagline: 'Gestione globale e integrata di patrimoni e progetti immobiliari d’élite',
  taglineEn: 'Global and integrated management of elite real estate assets and projects',
  url: 'https://www.morellibuilding.com',
  address: {
    legal: 'Via Alfredo Calzoni n. 1/3, 40128 Bologna (BO)',
    street: 'Via Alfredo Calzoni n. 1/3',
    city: '40128 Bologna (BO)',
    mapsUrl: 'https://www.google.com/maps/search/?api=1&query=Via+Alfredo+Calzoni+1%2F3+40128+Bologna',
    agencyOffices: [
      {
        label: 'Sede operativa Agenzia — Arcoveggio',
        address: "Via Dell'Arcoveggio 49/5, Bologna",
        mapsUrl: 'https://www.google.com/maps/search/?api=1&query=Via+dell+Arcoveggio+49%2F5+Bologna',
      },
      {
        label: 'Sede operativa Agenzia — Centro Storico',
        address: 'Piazza Minghetti 1, Bologna',
        mapsUrl: 'https://www.google.com/maps/search/?api=1&query=Piazza+Minghetti+1+Bologna',
      },
    ],
  },
  phone: '+39 051 2910413',
  phoneHref: 'tel:+390512910413',
  email: 'info@morellibuilding.com',
  pec: 'morellibuilding@legalmail.it',
  vat: '02222761203',
  agencyRole: 'Ruolo 668',
  privacyUrl: 'https://www.iubenda.com/privacy-policy/13527369',
  cookieUrl: 'https://www.iubenda.com/privacy-policy/13527369/cookie-policy',
} as const;

export const NAV_ITEMS = [
  { label: 'Home', href: '/' },
  { label: 'Chi siamo', href: '/chi-siamo/' },
  { label: 'Servizi', href: '/servizi/' },
  { label: 'Project Management', href: '/project-management/' },
  { label: 'Agenzia Immobiliare', href: '/agenzia-immobiliare/' },
  { label: 'News', href: '/news/' },
  { label: 'Dicono di me', href: '/dicono-di-me/' },
  { label: 'Contatti', href: '/contatti/' },
] as const;

export const TESTIMONIALS = [
  {
    name: 'Dott. Matteo Tamburini',
    role: 'Studio Gnudi | Bologna – Roma – Milano',
    quote:
      'Con Salvatore Morelli puoi dormire sonni tranquilli: prende in carico ogni dettaglio e trasforma i problemi in soluzioni, sempre con una tempestività e competenza straordinarie.',
    detail:
      'Ha seguito la ristrutturazione completa di un appartamento, consegnato in anticipo sui tempi previsti, e la successiva locazione ottenendo un incremento del canone del +40%.',
  },
  {
    name: 'Roberto Tunioli',
    role: 'Presidente e CEO, Fervi',
    quote: 'Empatico e preparato: un vero consulente!',
    motto: '«Fa quello che dice e dice quello che fa»',
  },
  {
    name: 'Marco Nuzzo',
    role: 'Family Officer, Famiglia L.C.D. Montezemolo',
    quote: 'Sa essere per tutti un punto di riferimento importante.',
  },
  {
    name: 'Maurizio Petta',
    role: 'Family Officer, Gruppo Seragnoli',
    quote: 'L’umanità è la sua forza.',
  },
  {
    name: 'Raffaele Simonelli',
    role: 'Imprenditore Edile',
    quote: 'La sua principale qualità è l’onestà.',
  },
  {
    name: 'Lina Mazzetti detta Lilly',
    role: '«La sindacalista dei valori»',
    quote: 'È un uomo che sa prima vedere e poi arginare le frane.',
    motto: '«Detto fatto»',
  },
] as const;

export const HISTORIC_PROJECTS = [
  {
    period: 'Dal 2011',
    name: 'Palazzo Tubertini',
    location: 'Bologna — Centro Storico',
    scale: '7.000 mq · XVIII secolo',
    role: 'Project Manager e Commercializzazione',
    description:
      'Recupero e valorizzazione di palazzo storico settecentesco a destinazione residenziale, commerciale e uffici.',
  },
  {
    period: 'Dal 2009',
    name: 'Borgo Residenziale Fungarino',
    location: 'Colline Bolognesi',
    scale: 'Complesso residenziale',
    role: 'Gestione patrimoniale',
    description:
      'Gestione integrata del borgo residenziale immerso nelle colline bolognesi.',
  },
  {
    period: '2005 – 2009',
    name: 'Palazzo Legnani-Pizzardi',
    location: 'Bologna — Centro Storico',
    scale: '24.000 mq · Palazzo storico',
    role: 'Project Manager e Commercializzazione',
    description:
      'Direzione tecnica, coordinamento generale e commercializzazione di uno dei più importanti complessi storici di Bologna.',
  },
  {
    period: '2000',
    name: 'Palazzo Marsili',
    location: 'Bologna — Centro Storico',
    scale: '7.000 mq · Palazzo storico',
    role: 'Commercializzazione',
    description:
      'Strategia di posizionamento e commercializzazione del prestigioso palazzo storico bolognese.',
  },
] as const;
