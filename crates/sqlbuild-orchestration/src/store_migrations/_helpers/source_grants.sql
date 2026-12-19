-- The old grants followed the renamed table. The view may have different default
-- grants, including grants to roles that had no access before the upgrade.
DO $$
DECLARE
    owner_id oid;
    owner_name name;
    entry record;
BEGIN
    SELECT relowner, pg_get_userbyid(relowner) INTO STRICT owner_id, owner_name
    FROM pg_class WHERE oid = 'sqb_source_links'::regclass;
    IF NOT has_table_privilege(owner_id, 'sqb_snapshot_nodes', 'SELECT') THEN
        RAISE EXCEPTION USING MESSAGE = format(
            'Source owner %I lacks SELECT on snapshot nodes. Store unchanged. If approved, run: GRANT SELECT ON %I.sqb_snapshot_nodes TO %I;',
            owner_name, current_schema(), owner_name);
    END IF;
    EXECUTE format('ALTER VIEW sqb_snapshot_sources OWNER TO %I', owner_name);

    FOR entry IN
        SELECT DISTINCT grantee FROM pg_class c,
            aclexplode(COALESCE(c.relacl, acldefault('r', c.relowner)))
        WHERE c.oid = 'sqb_snapshot_sources'::regclass
    LOOP
        EXECUTE format('REVOKE ALL ON sqb_snapshot_sources FROM %s',
            CASE WHEN entry.grantee = 0 THEN 'PUBLIC' ELSE entry.grantee::regrole::text END);
    END LOOP;

    FOR entry IN
        SELECT grantor, grantee, privilege_type, is_grantable, NULL::name AS col
        FROM pg_class c, aclexplode(COALESCE(c.relacl, acldefault('r', c.relowner)))
        WHERE c.oid = 'sqb_source_links'::regclass
        UNION ALL
        SELECT grantor, grantee, privilege_type, is_grantable, a.attname
        FROM pg_attribute a, aclexplode(a.attacl)
        WHERE a.attrelid = 'sqb_source_links'::regclass AND NOT a.attisdropped
    LOOP
        IF entry.grantor <> owner_id THEN
            RAISE EXCEPTION USING MESSAGE = format(
                'Delegated source grant cannot be transferred. Store unchanged. To remove this grant if approved, run: SET ROLE %s; REVOKE %s%s ON %I.sqb_snapshot_sources FROM %s RESTRICT; RESET ROLE;',
                entry.grantor::regrole::text, entry.privilege_type,
                CASE WHEN entry.col IS NULL THEN '' ELSE format(' (%I)', entry.col) END, current_schema(),
                CASE WHEN entry.grantee = 0 THEN 'PUBLIC' ELSE entry.grantee::regrole::text END);
        END IF;
        EXECUTE format('GRANT %s%s ON sqb_snapshot_sources TO %s%s',
            entry.privilege_type, CASE WHEN entry.col IS NULL THEN '' ELSE format(' (%I)', entry.col) END,
            CASE WHEN entry.grantee = 0 THEN 'PUBLIC' ELSE entry.grantee::regrole::text END,
            CASE WHEN entry.is_grantable THEN ' WITH GRANT OPTION' ELSE '' END);
    END LOOP;
END $$
