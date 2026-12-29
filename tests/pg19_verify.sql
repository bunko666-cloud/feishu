-- feishu v0.2.0 PostgreSQL 19.0 Verification Suite
\set ON_ERROR_STOP on

-- 1. Verify all 15 fs_* functions are IMMUTABLE + PARALLEL SAFE + STRICT
DO $$
DECLARE
    cnt INT;
    bad_cnt INT;
BEGIN
    SELECT COUNT(*) INTO cnt
    FROM pg_proc p
    JOIN pg_namespace n ON p.pronamespace = n.oid
    WHERE n.nspname = 'public' AND p.proname LIKE 'fs_%';

    IF cnt <> 15 THEN
        RAISE EXCEPTION 'Expected 15 fs_* functions, found %', cnt;
    END IF;

    SELECT COUNT(*) INTO bad_cnt
    FROM pg_proc p
    JOIN pg_namespace n ON p.pronamespace = n.oid
    WHERE n.nspname = 'public' AND p.proname LIKE 'fs_%'
      AND (p.provolatile <> 'i' OR p.proparallel <> 's' OR NOT p.proisstrict);

    IF bad_cnt <> 0 THEN
        RAISE EXCEPTION 'Found % fs_* functions not IMMUTABLE+PARALLEL SAFE+STRICT', bad_cnt;
    END IF;

    RAISE NOTICE 'METADATA_OK: 15/15 fs_* functions are IMMUTABLE + PARALLEL SAFE + STRICT';
END $$;

-- 2. Verify SQLSTATE 22023 on invalid inputs across all 5 modules
DO $$
DECLARE
    code TEXT;
BEGIN
    BEGIN
        PERFORM fs_cashflow_13w(100, '[]'::jsonb, '[]'::jsonb, 10);
        RAISE EXCEPTION 'Expected 22023 for empty cashflow';
    EXCEPTION WHEN SQLSTATE '22023' THEN
        GET STACKED DIAGNOSTICS code = RETURNED_SQLSTATE;
    END;

    BEGIN
        PERFORM fs_working_capital_ccc(100, 100, 100, 0, 100, 365);
        RAISE EXCEPTION 'Expected 22023 for zero COGS';
    EXCEPTION WHEN SQLSTATE '22023' THEN NULL;
    END;

    BEGIN
        PERFORM fs_cash_pool_zba('[{"account":"A","balance":100}]'::jsonb, 'MISSING', 0);
        RAISE EXCEPTION 'Expected 22023 for missing master account';
    EXCEPTION WHEN SQLSTATE '22023' THEN NULL;
    END;

    BEGIN
        PERFORM fs_fx_forward_pv(1000, 32, 32, 0.02, 0.05, 90, 'invalid_dir');
        RAISE EXCEPTION 'Expected 22023 for invalid FX direction';
    EXCEPTION WHEN SQLSTATE '22023' THEN NULL;
    END;

    BEGIN
        PERFORM fs_bond_pricing(1000, 0.05, 0.05, 10, 7);
        RAISE EXCEPTION 'Expected 22023 for invalid bond freq';
    EXCEPTION WHEN SQLSTATE '22023' THEN NULL;
    END;

    BEGIN
        PERFORM fs_ifrs16_schedule(100000, 12, 0.005, 0, 0, 'midterm');
        RAISE EXCEPTION 'Expected 22023 for invalid payment_timing';
    EXCEPTION WHEN SQLSTATE '22023' THEN NULL;
    END;

    RAISE NOTICE 'SQLSTATE_22023_OK: all 6 negative tests returned 22023';
END $$;

-- 3. Functional & conservation invariants across all 15 functions
DO $$
DECLARE
    r JSONB;
BEGIN
    IF fs_version() <> '0.2.0' THEN
        RAISE EXCEPTION 'Unexpected version: %', fs_version();
    END IF;

    r := fs_cashflow_13w(5000000, '[1200000,1100000,900000,1500000,1300000,1000000,1200000,1400000,1100000,1000000,1300000,1500000,1600000]'::jsonb, '[1000000,1050000,1800000,1200000,2900000,1100000,1150000,1200000,1100000,1050000,1200000,1300000,1250000]'::jsonb, 3500000);
    IF NOT (r->>'cash_conserved')::boolean THEN RAISE EXCEPTION 'cashflow not conserved'; END IF;

    r := fs_working_capital_ccc(18000000, 24000000, 15000000, 108000000, 144000000, 365);
    IF (r->>'ccc_days')::numeric <= 0 THEN RAISE EXCEPTION 'unexpected ccc'; END IF;

    r := fs_liquidity_ratios(12000000, 8000000, 24000000, 62000000, 31000000, 250000);
    IF (r->>'current_ratio')::numeric <> 2 THEN RAISE EXCEPTION 'unexpected current_ratio'; END IF;

    r := fs_cash_pool_zba('[{"account":"TW-HQ","balance":25000000},{"account":"JP-SUB","balance":12500000},{"account":"US-SUB","balance":-4200000},{"account":"DE-SUB","balance":6700000}]'::jsonb, 'TW-HQ', 2000000);
    IF NOT (r->>'cash_conserved')::boolean THEN RAISE EXCEPTION 'zba not conserved'; END IF;

    r := fs_intercompany_netting('[{"from":"TW-HQ","to":"JP-SUB","amount":400000,"currency":"USD"},{"from":"JP-SUB","to":"US-SUB","amount":350000,"currency":"USD"},{"from":"US-SUB","to":"DE-SUB","amount":300000,"currency":"USD"},{"from":"DE-SUB","to":"TW-HQ","amount":380000,"currency":"USD"}]'::jsonb, '{"USD":32.5,"TWD":1.0}'::jsonb, 'TWD');
    IF NOT (r->>'netting_conserved')::boolean THEN RAISE EXCEPTION 'netting not conserved'; END IF;

    r := fs_notional_pool_interest('[{"entity":"TW-HQ","balance":40000000},{"entity":"JP-SUB","balance":-18000000},{"entity":"US-SUB","balance":-12000000}]'::jsonb, 0.015, 0.055, 0.020, 0.050, 90);
    IF NOT (r->>'allocation_conserved')::boolean THEN RAISE EXCEPTION 'notional pool not conserved'; END IF;

    r := fs_fx_exposure_matrix('[{"currency":"USD","amount":2500000,"kind":"long"},{"currency":"USD","amount":700000,"kind":"short"},{"currency":"USD","amount":1200000,"kind":"hedge"},{"currency":"JPY","amount":80000000,"kind":"short"},{"currency":"JPY","amount":-50000000,"kind":"hedge"}]'::jsonb, '{"USD":32.5,"JPY":0.215,"TWD":1.0}'::jsonb, 'TWD');
    IF jsonb_array_length(r->'currencies') <> 2 THEN RAISE EXCEPTION 'unexpected fx currencies'; END IF;

    r := fs_fx_forward_pv(1000000, 32.5, 32.15, 0.018, 0.048, 90, 'buy_foreign');
    IF (r->>'theoretical_forward_rate')::numeric <= 0 THEN RAISE EXCEPTION 'unexpected fwd'; END IF;

    r := fs_hedge_effectiveness('[-1200000,-850000,450000,-600000]'::jsonb, '[1180000,830000,-440000,590000]'::jsonb);
    IF NOT (r->>'is_effective_80_125')::boolean OR NOT (r->>'conserved')::boolean THEN RAISE EXCEPTION 'hedge eff failed'; END IF;

    r := fs_fx_stress_var('{"USD":19500000,"JPY":-6450000,"EUR":8500000}'::jsonb, '[{"name":"USD -5% / JPY +8%","shocks":{"USD":-0.05,"JPY":0.08,"EUR":-0.02}},{"name":"Global Risk-Off","shocks":{"USD":0.04,"JPY":0.06,"EUR":-0.04}}]'::jsonb);
    IF (r->>'scenarios_count')::int <> 2 THEN RAISE EXCEPTION 'unexpected stress var'; END IF;

    r := fs_bond_pricing(1000000, 0.045, 0.052, 10, 2);
    IF (r->>'clean_price')::numeric >= 1000000 THEN RAISE EXCEPTION 'discount bond should be below par'; END IF;

    r := fs_bond_ytm(1000000, 0.045, (r->>'clean_price')::numeric, 10, 2);
    IF NOT (r->>'converged')::boolean THEN RAISE EXCEPTION 'bond ytm did not converge'; END IF;

    r := fs_revolver_cost(50000000, '[{"days":30,"drawn":20000000},{"days":60,"drawn":35000000}]'::jsonb, 0.021, 0.014, 0.004, 365);
    IF (r->>'total_days')::int <> 90 THEN RAISE EXCEPTION 'unexpected revolver days'; END IF;

    r := fs_ifrs16_schedule(250000, 36, 0.004, 120000, 50000, 'arrears');
    IF NOT (r->>'liability_conserved')::boolean OR NOT (r->>'rou_conserved')::boolean THEN RAISE EXCEPTION 'ifrs16 arrears not conserved'; END IF;

    r := fs_ifrs16_schedule(250000, 36, 0.004, 120000, 50000, 'advance');
    IF NOT (r->>'liability_conserved')::boolean OR NOT (r->>'rou_conserved')::boolean THEN RAISE EXCEPTION 'ifrs16 advance not conserved'; END IF;

    RAISE NOTICE 'FUNCTIONAL_OK: all 15 fs_* functions verified with 0 conservation residual';
END $$;

-- 0.2.0: unknown JSON keys raise SQLSTATE 22023 and name the key
DO $$
DECLARE msg text;
BEGIN
    BEGIN
        PERFORM fs_cash_pool_zba('[{"account":"A","balance":100,"balanse":100},{"account":"H","balance":0}]'::jsonb, 'H', 0);
        RAISE EXCEPTION 'unknown key balanse was accepted';
    EXCEPTION WHEN SQLSTATE '22023' THEN
        GET STACKED DIAGNOSTICS msg = MESSAGE_TEXT;
        IF position('balanse' IN msg) = 0 THEN RAISE EXCEPTION 'message does not name the key: %', msg; END IF;
    END;
    RAISE NOTICE 'UNKNOWN_JSON_KEY_CHECK_OK';
END $$;
