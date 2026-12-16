<script lang="ts">
	// Rollscan's lockup (brand/logo-lockup-dark.svg): the same mark and lettering as the app.
	import lockup from '../../../../brand/logo-lockup-dark.svg?raw';
</script>

<span class="brand" aria-hidden="true">{@html lockup}</span>

<style>
	.brand {
		display: inline-flex;
		align-items: center;
		height: 1.375rem;
	}
	.brand :global(svg) {
		height: 100%;
		width: auto;
	}
</style>
