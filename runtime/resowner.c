/*
 * The resource owners' calls of PostgreSQL 17 for an older core
 * (include/tessera/compat.h). A module's resources are kept in a list of
 * its own, and a callback of resource release, registered with the first
 * of them, releases those of the owner the core is releasing: the core
 * makes that owner the current one while it calls the callbacks. A
 * resource left at a commit is released with a warning, as PostgreSQL 17
 * warns of one.
 */
#include "postgres.h"

#include "utils/memutils.h"
#include "utils/resowner.h"

typedef struct TessResource
{
	struct TessResource *next;
	ResourceOwner owner;
	Datum		value;
	const ResourceOwnerDesc *kind;
} TessResource;

static TessResource *resources = NULL;
/* The cell ResourceOwnerEnlarge reserves, so that a remember cannot fail. */
static TessResource *spare = NULL;
static bool registered = false;

static void
release_resources(ResourceReleasePhase phase, bool isCommit, bool isTopLevel, void *arg)
{
	TessResource **link = &resources;

	while (*link != NULL)
	{
		TessResource *resource = *link;

		if (resource->owner != CurrentResourceOwner ||
			resource->kind->release_phase != phase)
		{
			link = &resource->next;
			continue;
		}
		*link = resource->next;
		if (isCommit)
			elog(WARNING, "resource was not closed: %s", resource->kind->name);
		resource->kind->ReleaseResource(resource->value);
		pfree(resource);
	}
}

void
tess_resource_owner_enlarge(ResourceOwner owner)
{
	(void) owner;
	if (spare == NULL)
		spare = MemoryContextAllocZero(TopMemoryContext, sizeof(TessResource));
	if (!registered)
	{
		RegisterResourceReleaseCallback(release_resources, NULL);
		registered = true;
	}
}

void
tess_resource_owner_remember(ResourceOwner owner, Datum value, const ResourceOwnerDesc *kind)
{
	TessResource *resource = spare;

	if (resource == NULL)
		elog(ERROR, "ResourceOwnerEnlarge was not called before ResourceOwnerRemember");
	spare = NULL;
	resource->owner = owner;
	resource->value = value;
	resource->kind = kind;
	resource->next = resources;
	resources = resource;
}

void
tess_resource_owner_forget(ResourceOwner owner, Datum value, const ResourceOwnerDesc *kind)
{
	for (TessResource **link = &resources; *link != NULL; link = &(*link)->next)
	{
		TessResource *resource = *link;

		if (resource->owner == owner && resource->value == value && resource->kind == kind)
		{
			*link = resource->next;
			pfree(resource);
			return;
		}
	}
	elog(ERROR, "%s %p is not owned by its resource owner", kind->name, DatumGetPointer(value));
}
