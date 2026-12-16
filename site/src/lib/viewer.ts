// A 3D view of a printed part (STL) or of the assembled scanner (glTF): drag to turn it,
// Ctrl + scroll or pinch to zoom. three.js is only downloaded when a view is about to be seen,
// and the view only draws when something moves.
import {
	AmbientLight,
	Box3,
	BufferGeometry,
	Color,
	DirectionalLight,
	GridHelper,
	Group,
	HemisphereLight,
	Mesh,
	MeshStandardMaterial,
	type Object3D,
	PerspectiveCamera,
	Scene,
	Sphere,
	SRGBColorSpace,
	Vector3,
	WebGLRenderer,
} from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { STLLoader } from 'three/addons/loaders/STLLoader.js';

export interface Viewer {
	show(src: string, color?: string): Promise<void>;
}

const css = (el: Element, name: string) => getComputedStyle(el).getPropertyValue(name).trim();

export function createViewer(host: HTMLElement): Viewer {
	const canvas = host.querySelector('canvas');
	if (!canvas) throw new Error('The 3D view needs a <canvas> inside its element.');

	// See-through, so a stage can show its own light behind the model (--color-stage: transparent).
	const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true });
	renderer.outputColorSpace = SRGBColorSpace;
	renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));

	const scene = new Scene();
	const stage = css(host, '--color-stage');
	if (stage && stage !== 'transparent') scene.background = new Color(stage);
	scene.add(new HemisphereLight(0xffffff, 0x303030, 1.6));
	scene.add(new AmbientLight(0xffffff, 0.25));
	const key = new DirectionalLight(0xffffff, 2.2);
	key.position.set(-1.5, 3, 2);
	scene.add(key);
	const rim = new DirectionalLight(0xffffff, 0.8);
	rim.position.set(2, 1.5, -2.5);
	scene.add(rim);

	const camera = new PerspectiveCamera(32, 1, 0.1, 5000);
	const controls = new OrbitControls(camera, canvas);
	controls.enableDamping = true;
	controls.enablePan = false;
	// The page must still scroll over the view. A plain wheel scrolls the page: it zooms only
	// with Ctrl or Cmd held (a trackpad pinch sends Ctrl too). The listener runs before
	// OrbitControls', on the way down to the canvas, and stops the wheel reaching it.
	host.addEventListener(
		'wheel',
		(e) => {
			if (!e.ctrlKey && !e.metaKey) e.stopPropagation();
		},
		{ capture: true },
	);
	// A one-finger vertical swipe scrolls the page; a sideways drag still turns the model and
	// two fingers still zoom. OrbitControls sets "none" on the canvas, which would trap it.
	canvas.style.touchAction = 'pan-y';

	let model: Object3D | undefined;
	let grid: GridHelper | undefined;
	let frame = 0;
	let visible = true;

	// One frame at a time, and only while something moves (a drag, or the damping after it).
	// `frame` stays set while drawing, so the "change" that update() fires schedules nothing.
	const draw = () => {
		const moving = controls.update();
		renderer.render(scene, camera);
		frame = 0;
		if (moving && visible) redraw();
	};
	const redraw = () => {
		if (!frame) frame = requestAnimationFrame(draw);
	};
	controls.addEventListener('change', redraw);

	const resize = () => {
		const { clientWidth: w, clientHeight: h } = canvas;
		if (!w || !h) return;
		renderer.setSize(w, h, false);
		camera.aspect = w / h;
		camera.updateProjectionMatrix();
		redraw();
	};
	new ResizeObserver(resize).observe(canvas);
	new IntersectionObserver(([entry]) => {
		visible = entry.isIntersecting;
		if (visible) redraw();
	}).observe(canvas);

	/** Fits the camera to the model, looking down at it from the front left, like the renders. */
	const frameModel = (object: Object3D) => {
		const box = new Box3().setFromObject(object);
		const sphere = box.getBoundingSphere(new Sphere());
		const distance = sphere.radius / Math.sin((camera.fov * Math.PI) / 360);
		const direction = new Vector3(-0.55, 0.62, 0.95).normalize();
		camera.position.copy(sphere.center).addScaledVector(direction, distance * 0.8);
		camera.near = distance / 100;
		camera.far = distance * 10;
		camera.updateProjectionMatrix();
		controls.target.copy(sphere.center);
		controls.minDistance = sphere.radius * 0.6;
		controls.maxDistance = distance * 3;

		if (grid) scene.remove(grid);
		const size = Math.ceil((sphere.radius * 3) / 10) * 10;
		const line = new Color(css(host, '--color-stage-grid') || '#1f1f1f');
		grid = new GridHelper(size, size / 10, line, line);
		grid.position.set(sphere.center.x, box.min.y - 0.01, sphere.center.z);
		scene.add(grid);
	};

	return {
		async show(src, color = '#9ca3af') {
			const holder = new Group();
			if (src.endsWith('.stl')) {
				const geometry: BufferGeometry = await new STLLoader().loadAsync(src);
				geometry.computeVertexNormals();
				holder.add(
					new Mesh(geometry, new MeshStandardMaterial({ color, roughness: 0.55, metalness: 0.05 })),
				);
				// STL files from the CAD script are Z-up; three.js is Y-up (glTF already is).
				holder.rotation.x = -Math.PI / 2;
			} else {
				const object = (await new GLTFLoader().loadAsync(src)).scene;
				object.traverse((o) => {
					if (o instanceof Mesh && o.material instanceof MeshStandardMaterial) {
						o.material.roughness = 0.55;
						o.material.metalness = 0.05;
					}
				});
				holder.add(object);
			}
			if (model) scene.remove(model);
			model = holder;
			scene.add(holder);
			frameModel(holder);
			resize();
		},
	};
}
