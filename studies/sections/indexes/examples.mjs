// Fictional excerpts of index.collections, not signed documents. Names are
// local labels for publisher keys; the publisher is not a field on a release.
const atlas = {
  id: 'coast-atlas', generation: 3, bytes: 24360512, format: 'omnibin',
  summary: { title: 'Coast atlas', kind: 'map' },
  sha256: '8c7402442e4efde7121f1c5a361923cd76546ad74fed67fdc73f5bd4e2e04283'
};
const radio = {
  id: 'radio-repair', generation: 2, bytes: 9102531, format: 'omnibin',
  summary: { title: 'Radio repair', kind: 'manual' },
  sha256: 'b9e152958fcc3d32c8b90308ba7489d82adc692d431c2ea93fcfda08b81b09c9'
};

export const sources = [
  {
    name: 'Tide Press',
    publisher: 'a7a4a4e919e803c0fc94ff7f693be2328a71bf747b99a344efe3474c46654874',
    collections: [atlas, {
      id: 'tide-tables', generation: 1, bytes: 316194, format: 'omnibin',
      summary: { title: 'Tide tables', kind: 'reference' },
      sha256: '95a95dda82401fed340b740a51df2ac1d12548fa5b7879a811b7adb6b9539943'
    }]
  },
  {
    name: 'Relay',
    publisher: '123d74b61f23cc4e168d285f1ab17eb589a9e66c188ba6407d43baf79814a9af',
    collections: [radio, {
      id: 'circuits', generation: 4, bytes: 5018244, format: 'omnibin',
      summary: { title: 'Circuit notes', kind: 'reference' },
      sha256: '54049f6c310fabe65568624a44f0769ec4ff3a58e92c1b792ddcca62d5f72d65'
    }]
  },
  {
    name: 'Folio',
    publisher: 'fd148714148414e217e03d0893547dbf4fe611682b2993ccf2a66d36488f65a5',
    collections: [{ ...atlas, generation: 1 }, {
      ...radio, generation: 1, bytes: 7438905,
      sha256: '400e99108349eb236dbc142a04ab0226f462e8cc5e0ed4515a7ba31269553b37'
    }, {
      id: 'type', generation: 1, bytes: 14640510, format: 'omnibin',
      summary: { title: 'Type specimens', kind: 'book' },
      sha256: 'cf768fc3e555b858a3123fecff70dbde2d9f989edd7998a0fd76b6030dcd853a'
    }]
  }
];

// Group for display only. A matching id is not proof of matching contents;
// generations belong to the (publisher, id) pair, never to the whole shelf.
export function catalogue(selected) {
  const groups = new Map();
  for (const source of selected) {
    for (const release of source.collections) {
      if (!groups.has(release.id)) groups.set(release.id, []);
      groups.get(release.id).push({ source, release });
    }
  }
  return groups;
}
