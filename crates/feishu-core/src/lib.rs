pub mod debt;
pub mod error;
pub mod fixed;
pub mod fx;
pub mod lease;
pub mod liquidity;
pub mod model;
pub mod pooling;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;
    use fixed::Fixed;
    use model::*;
    use std::collections::BTreeMap;

    fn f(s: &str) -> Fixed {
        Fixed::parse_str(s).unwrap()
    }

    #[test]
    fn test_cashflow_13w_conservation() {
        let inflows = vec![f("120000"); 13];
        let mut outflows = vec![f("110000"); 13];
        outflows[4] = f("280000");
        let out = liquidity::cashflow_13w(f("200000"), &inflows, &outflows, f("100000")).unwrap();
        assert!(out.cash_conserved);
        assert_eq!(out.conservation_residual, Fixed::ZERO);
        assert_eq!(out.weeks_count, 13);
        assert_eq!(out.min_cash_week, 5);
        assert!(out.peak_shortfall > Fixed::ZERO);
    }

    #[test]
    fn test_working_capital_and_liquidity() {
        let ccc = liquidity::working_capital_ccc(
            f("1500000"),
            f("2000000"),
            f("1200000"),
            f("9000000"),
            f("12000000"),
            f("365"),
        )
        .unwrap();
        assert!(ccc.ccc_days > Fixed::ZERO);
        let liq = liquidity::liquidity_ratios(
            f("500000"),
            f("300000"),
            f("700000"),
            f("2000000"),
            f("1000000"),
            f("10000"),
        )
        .unwrap();
        assert_eq!(liq.current_ratio, f("2"));
        assert_eq!(liq.quick_ratio, f("1.5"));
        assert_eq!(liq.cash_runway_days, Some(f("80")));
    }

    #[test]
    fn test_cash_pool_zba_conservation() {
        let accts = vec![
            PoolAccountInput { account: "TW-HQ".into(), balance: f("500000"), entity: None },
            PoolAccountInput { account: "JP-SUB".into(), balance: f("320000"), entity: None },
            PoolAccountInput { account: "US-SUB".into(), balance: f("-80000"), entity: None },
        ];
        let out = pooling::cash_pool_zba(&accts, "TW-HQ", f("50000")).unwrap();
        assert!(out.cash_conserved);
        assert_eq!(out.conservation_residual, Fixed::ZERO);
        assert_eq!(out.total_opening_cash, f("740000"));
        assert_eq!(out.total_ending_cash, f("740000"));
        assert_eq!(out.master_ending_balance, f("640000"));
    }

    #[test]
    fn test_intercompany_netting_conservation() {
        let invs = vec![
            IntercompanyInvoiceInput { from: "TW".into(), to: "JP".into(), amount: f("100000"), currency: "USD".into() },
            IntercompanyInvoiceInput { from: "JP".into(), to: "US".into(), amount: f("80000"), currency: "USD".into() },
            IntercompanyInvoiceInput { from: "US".into(), to: "TW".into(), amount: f("90000"), currency: "USD".into() },
        ];
        let mut rates = BTreeMap::new();
        rates.insert("USD".into(), f("32"));
        let out = pooling::intercompany_netting(&invs, &rates, "TWD").unwrap();
        assert!(out.netting_conserved);
        assert_eq!(out.conservation_residual, Fixed::ZERO);
        assert!(out.netting_efficiency_pct > f("80"));
    }

    #[test]
    fn test_notional_pool_zero_residual() {
        let bals = vec![
            NotionalBalanceInput { entity: "TW".into(), balance: f("10000000") },
            NotionalBalanceInput { entity: "JP".into(), balance: f("-6000000") },
            NotionalBalanceInput { entity: "DE".into(), balance: f("-2000000") },
        ];
        let out = pooling::notional_pool_interest(
            &bals,
            f("0.015"),
            f("0.055"),
            f("0.020"),
            f("0.050"),
            f("90"),
        )
        .unwrap();
        assert!(out.allocation_conserved);
        assert_eq!(out.allocation_residual, Fixed::ZERO);
        assert!(out.total_interest_benefit > Fixed::ZERO);
    }

    #[test]
    fn test_fx_suite() {
        let pos = vec![
            FxPositionInput { currency: "USD".into(), amount: f("1000000"), kind: "long".into() },
            FxPositionInput { currency: "USD".into(), amount: f("300000"), kind: "short".into() },
            FxPositionInput { currency: "USD".into(), amount: f("500000"), kind: "hedge".into() },
        ];
        let mut rates = BTreeMap::new();
        rates.insert("USD".into(), f("32.5"));
        let mat = fx::fx_exposure_matrix(&pos, &rates, "TWD").unwrap();
        assert_eq!(mat.currencies[0].unhedged_orig, f("200000"));

        let fwd = fx::fx_forward_pv(f("1000000"), f("32.5"), f("32.0"), f("0.02"), f("0.05"), f("90"), "buy_foreign").unwrap();
        assert!(fwd.theoretical_forward_rate < f("32.5"));

        let he = fx::hedge_effectiveness(
            &[f("-100000"), f("-50000"), f("30000")],
            &[f("98000"), f("51000"), f("-29000")],
        )
        .unwrap();
        assert!(he.is_effective_80_125);
        assert!(he.conserved);

        let mut exp = BTreeMap::new();
        exp.insert("USD".into(), f("6500000"));
        let mut s1 = BTreeMap::new();
        s1.insert("USD".into(), f("-0.05"));
        let sv = fx::fx_stress_var(&exp, &[FxShockScenarioInput { name: "USD -5%".into(), shocks: s1 }]).unwrap();
        assert_eq!(sv.worst_pnl_base, f("-325000"));
    }

    #[test]
    fn test_bond_pricing_ytm_roundtrip_and_revolver() {
        let p = debt::bond_pricing(f("1000"), f("0.05"), f("0.06"), 10, 2).unwrap();
        let y = debt::bond_ytm(f("1000"), f("0.05"), p.clean_price, 10, 2).unwrap();
        assert!(y.converged);
        assert!((y.ytm.to_f64() - 0.06).abs() < 1e-4);

        let rev = debt::revolver_cost(
            f("10000000"),
            &[
                RevolverDrawInput { days: 30, drawn: f("6000000") },
                RevolverDrawInput { days: 60, drawn: f("3000000") },
            ],
            f("0.035"),
            f("0.015"),
            f("0.005"),
            360,
        )
        .unwrap();
        assert_eq!(rev.total_days, 90);
        assert_eq!(rev.weighted_avg_drawn, f("4000000"));
    }

    #[test]
    fn test_ifrs16_arrears_and_advance_conservation() {
        let arr = lease::ifrs16_schedule(f("100000"), 12, f("0.005"), f("15000"), f("5000"), "arrears").unwrap();
        assert!(arr.liability_conserved);
        assert!(arr.rou_conserved);
        assert_eq!(arr.ending_liability, Fixed::ZERO);
        assert_eq!(arr.ending_rou, Fixed::ZERO);

        let adv = lease::ifrs16_schedule(f("100000"), 12, f("0.005"), f("15000"), f("5000"), "advance").unwrap();
        assert!(adv.liability_conserved);
        assert!(adv.rou_conserved);
        assert_eq!(adv.ending_liability, Fixed::ZERO);
        assert_eq!(adv.ending_rou, Fixed::ZERO);
    }
}
