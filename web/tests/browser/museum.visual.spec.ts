import { test, expect, openViewer, setPose, type CameraPose } from "./helpers";

const resources = {
  grass: "15913695d01d2b3a1fbe9f102de8b35ae8daae0bb7c027f6ffac58d4f05f3825",
  barrel: "e5298305bf96301e845b64f63f626acced3f3d546e600215f983ddef950f81d4",
  stone: "c9a11db49081b5b7f0dd31f37a0f2c0d143336ced9ffa2d3ed1114945d358aad",
  industry6: "c171f9f2987ff8ee78d56ead7cf5ca29cee032b7d3ef4a7de198d2f71dcc526e",
  industryA2: "19b92844e57518db8d998acf21a9737938983138f566fde7a8ed2b177f883758",
  woodReel: "1175ae798b6fe8de2c96bce1e2f348ff20491d9930f6c140bebf0c9dc00be854",
  woodTable: "26fc4d5e072553ca432a8a98e6edefd715888018e8283f8bbbb965aad65a6007",
  room: "ed53c55ca8cd2a0cbabf67383d76870f8a0dafb23a41e2348bbc05e529a2aded",
  countryHouse: "f53aa977ebab9ae27d41f5e3236cc5a56f57cf15ed77eb03d1dcca42a0e23c49",
  countryHouseK750: "fa0dd8e6a8058f20174da027c42b01340eeb66537b987ba3d8a034b5604113e4",
  sky: "1666017415cdfa39fe3c458a379c37f69a3da7db83c9728c5b2c5784194f5244",
  roomZ1: "4ba85caf5d17b4fec48070fc18d19073ec8bcf13f4e3f3fa9ff2c471f7e0702c",
  killerK500: "4894ffd0292f6931070413692a6e54b58e6d2539fb8796ccb05311700056772b",
  killerK750: "068476007409c1aa399d94e39b5ce009042463287c3ab2643457926832100c7a",
} as const;

const views: Array<{
  name: string;
  resource: keyof typeof resources;
  textureSet?: string;
  pose?: CameraPose;
}> = [
  { name: "grass-set-0-default", resource: "grass" },
  { name: "grass-set-1-grazing", resource: "grass", textureSet: "set-1", pose: { yawOffset: 0.7, pitch: 0.08 } },
  { name: "barrel-set-1-underside", resource: "barrel", textureSet: "set-1", pose: { yawOffset: 1.1, pitch: -0.65 } },
  { name: "stone-faithful-bottom", resource: "stone", textureSet: "set-1", pose: { pitch: -0.8, inspection: false } },
  { name: "stone-inspection-bottom", resource: "stone", textureSet: "set-1", pose: { pitch: -0.8, inspection: true } },
  { name: "industry-6-default", resource: "industry6", textureSet: "set-1" },
  { name: "industry-6-rotated", resource: "industry6", textureSet: "set-1", pose: { yawOffset: 1.4, pitch: 0.2 } },
  { name: "industry-a2-default", resource: "industryA2", textureSet: "set-1" },
  { name: "industry-a2-rotated", resource: "industryA2", textureSet: "set-1", pose: { yawOffset: 1.4, pitch: 0.2 } },
  { name: "wood-reel-default", resource: "woodReel" },
  { name: "wood-reel-rear", resource: "woodReel", pose: { yawOffset: Math.PI } },
  { name: "wood-table-default", resource: "woodTable" },
  { name: "room-control-default", resource: "room" },
  { name: "country-house-default", resource: "countryHouse" },
  { name: "country-house-k750-default", resource: "countryHouseK750" },
  { name: "sky-faithful-default", resource: "sky", pose: { inspection: false } },
  { name: "sky-explicit-inspection", resource: "sky", pose: { inspection: true } },
  { name: "room-z1-faithful-default", resource: "roomZ1", pose: { inspection: false } },
  { name: "room-z1-explicit-inspection", resource: "roomZ1", pose: { inspection: true } },
  { name: "killer-k500-rear-frame-0", resource: "killerK500", pose: { animationTimeMs: 0 } },
  { name: "killer-k500-front-frame-0", resource: "killerK500", pose: { yawOffset: Math.PI, animationTimeMs: 0 } },
  { name: "killer-k750-rear-frame-0", resource: "killerK750", pose: { animationTimeMs: 0 } },
  { name: "killer-k750-front-frame-0", resource: "killerK750", pose: { yawOffset: Math.PI, animationTimeMs: 0 } },
];

for (const view of views) {
  test(`${view.name} preserves browser pixels`, async ({ page, browserErrors: _browserErrors }) => {
    const { canvas } = await openViewer(page, resources[view.resource], view.textureSet);
    await setPose(page, view.pose);
    await expect(canvas).toHaveScreenshot(`${view.name}.png`);
  });
}
